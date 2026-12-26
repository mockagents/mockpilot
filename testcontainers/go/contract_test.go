package mockpilot

import (
	"context"
	"encoding/json"
	"io"
	"net/http"
	"net/http/httptest"
	"os"
	"reflect"
	"strings"
	"testing"
	"time"
)

func loadContract(t *testing.T) map[string]interface{} {
	t.Helper()
	data, err := os.ReadFile("../../fixtures/admin-contract.json")
	if err != nil {
		t.Fatal(err)
	}
	var fixture map[string]interface{}
	if err := json.Unmarshal(data, &fixture); err != nil {
		t.Fatal(err)
	}
	return fixture
}

func exampleStub(t *testing.T) StubMapping {
	t.Helper()
	source := loadContract(t)["createStub"].(map[string]interface{})
	request := source["request"].(map[string]interface{})
	response := source["response"].(map[string]interface{})
	return StubMapping{Name: source["name"].(string),
		Request:  RequestPattern{Method: request["method"].(string), URLPath: request["url"].(map[string]interface{})["value"].(string)},
		Response: ResponseDefinition{Status: int(response["status"].(float64)), JSONBody: response["body"].(map[string]interface{})["value"], Headers: map[string]string{"Content-Type": "application/json"}},
	}
}

func TestCanonicalFixtureWire(t *testing.T) {
	var captured []map[string]interface{}
	ts := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.Header.Get("X-API-Key") != "test-key" {
			t.Error("missing API key")
		}
		var payload map[string]interface{}
		if err := json.NewDecoder(r.Body).Decode(&payload); err != nil {
			t.Error(err)
		}
		captured = append(captured, payload)
		w.Header().Set("Content-Type", "application/json")
		w.WriteHeader(201)
		w.Write([]byte(`{"id":"example"}`))
	}))
	defer ts.Close()
	client := NewClient(ts.URL).WithAPIKey("test-key")
	ctx := context.Background()
	if _, err := client.StubFor(ctx, exampleStub(t)); err != nil {
		t.Fatal(err)
	}
	delete(captured[0], "id")
	if !reflect.DeepEqual(captured[0], loadContract(t)["createStub"]) {
		t.Fatalf("wire mismatch: %#v", captured[0])
	}
	if _, err := client.BatchCreateStubs(ctx, []StubMapping{exampleStub(t)}); err != nil {
		t.Fatal(err)
	}
	if len(captured[1]["stubs"].([]interface{})) != 1 {
		t.Fatal("wrong batch envelope")
	}
	if err := client.BatchDeleteStubs(ctx, []string{"example"}); err != nil {
		t.Fatal(err)
	}
	if !reflect.DeepEqual(captured[2]["ids"], []interface{}{"example"}) {
		t.Fatal("wrong delete envelope")
	}
	spec := loadContract(t)["openApiImport"].(map[string]interface{})["spec"].(string)
	if err := client.ImportOpenAPI(ctx, spec); err != nil {
		t.Fatal(err)
	}
	if captured[3]["spec"] != spec {
		t.Fatal("wrong import envelope")
	}
	if err := client.ImportOpenAPI(ctx, "openapi: '3.0.0'"); err != nil {
		t.Fatal(err)
	}
	if captured[4]["spec"] != "openapi: '3.0.0'" {
		t.Fatal("YAML was not wrapped")
	}
	if err := client.BatchDeleteStubs(ctx, nil); err != nil {
		t.Fatal(err)
	}
	if !reflect.DeepEqual(captured[5]["ids"], []interface{}{}) {
		t.Fatal("nil IDs must serialize as an empty array")
	}
}

func TestServiceConformance(t *testing.T) {
	admin, mock := os.Getenv("MOCKPILOT_ADMIN_URL"), strings.TrimRight(os.Getenv("MOCKPILOT_MOCK_URL"), "/")
	if admin == "" || mock == "" {
		t.Skip("Set disposable server URLs to run conformance")
	}
	client := NewClient(admin).WithAPIKey(os.Getenv("MOCKPILOT_API_KEY"))
	ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
	defer cancel()
	if err := client.Reset(ctx); err != nil {
		t.Fatal(err)
	}
	defer func() {
		if err := client.Reset(context.Background()); err != nil {
			t.Error(err)
		}
	}()
	check := func(path string, status int) []byte {
		t.Helper()
		httpClient := &http.Client{Timeout: 5 * time.Second}
		resp, err := httpClient.Get(mock + path)
		if err != nil {
			t.Fatal(err)
		}
		defer resp.Body.Close()
		body, err := io.ReadAll(resp.Body)
		if err != nil {
			t.Fatal(err)
		}
		if resp.StatusCode != status {
			t.Fatalf("%s: got %d want %d: %s", path, resp.StatusCode, status, body)
		}
		return body
	}
	id, err := client.StubFor(ctx, exampleStub(t))
	if err != nil {
		t.Fatal(err)
	}
	var body map[string]string
	if err := json.Unmarshal(check("/api/hello", 200), &body); err != nil || body["message"] != "hello" {
		t.Fatalf("unexpected body: %v %v", body, err)
	}
	stored, err := client.GetStub(ctx, id)
	if err != nil {
		t.Fatal(err)
	}
	var storedStub struct {
		ID string `json:"id"`
	}
	if err := json.Unmarshal(stored, &storedStub); err != nil || storedStub.ID != id {
		t.Fatalf("get returned wrong stub: %s", stored)
	}
	batch, err := client.BatchCreateStubs(ctx, []StubMapping{
		{Request: RequestPattern{Method: "GET", URLPath: "/first"}, Response: ResponseDefinition{Status: 200, Body: "first"}},
		{Request: RequestPattern{Method: "GET", URLPath: "/second"}, Response: ResponseDefinition{Status: 201, Body: "second"}},
	})
	if err != nil {
		t.Fatal(err)
	}
	var result struct {
		Stubs []struct {
			ID string `json:"id"`
		} `json:"stubs"`
	}
	if err := json.Unmarshal(batch, &result); err != nil {
		t.Fatal(err)
	}
	if len(result.Stubs) != 2 {
		t.Fatal("expected two created stubs")
	}
	check("/second", 201)
	if err := client.BatchDeleteStubs(ctx, []string{result.Stubs[0].ID, result.Stubs[1].ID}); err != nil {
		t.Fatal(err)
	}
	check("/second", 404)
	spec := loadContract(t)["openApiImport"].(map[string]interface{})["spec"].(string)
	if err := client.ImportOpenAPI(ctx, spec); err != nil {
		t.Fatal(err)
	}
	check("/imported", 200)
	journal, err := client.GetJournalCount(ctx)
	if err != nil {
		t.Fatal(err)
	}
	var count struct {
		Count int `json:"count"`
	}
	if err := json.Unmarshal(journal, &count); err != nil || count.Count < 4 {
		t.Fatalf("unexpected journal count: %s", journal)
	}
	if err := client.DeleteStub(ctx, id); err != nil {
		t.Fatal(err)
	}
	check("/api/hello", 404)
}

func TestNativeAndConvenienceMatchersCannotBeMixed(t *testing.T) {
	_, err := canonicalStub(StubMapping{Request: RequestPattern{Headers: map[string]StringMatcher{"X-Test": {Type: "Present", EqualTo: "yes"}}}})
	if err == nil {
		t.Fatal("expected ambiguous matcher to fail")
	}
}
