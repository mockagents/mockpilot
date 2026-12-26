package mockpilot

import (
	"context"
	"encoding/json"
	"io"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
)

// --- Stubs ---

func TestStubFor(t *testing.T) {
	ts := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.Method != "POST" || r.URL.Path != "/stubs" {
			t.Errorf("unexpected %s %s", r.Method, r.URL.Path)
		}
		w.WriteHeader(201)
		w.Write([]byte(`{"id":"abc-123"}`))
	}))
	defer ts.Close()

	client := NewClient(ts.URL)
	id, err := client.StubFor(context.Background(), StubMapping{
		Request:  RequestPattern{Method: "GET", URLPath: "/api/test"},
		Response: ResponseDefinition{Status: 200, Body: `{"ok":true}`},
	})
	if err != nil {
		t.Fatalf("StubFor: %v", err)
	}
	if id != "abc-123" {
		t.Fatalf("got id %q, want %q", id, "abc-123")
	}
}

func TestListStubs(t *testing.T) {
	ts := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.Method != "GET" || r.URL.Path != "/stubs" {
			t.Errorf("unexpected %s %s", r.Method, r.URL.Path)
		}
		w.WriteHeader(200)
		w.Write([]byte(`{"stubs":[{"id":"s1"},{"id":"s2"}]}`))
	}))
	defer ts.Close()

	client := NewClient(ts.URL)
	raw, err := client.ListStubs(context.Background())
	if err != nil {
		t.Fatalf("ListStubs: %v", err)
	}
	var result map[string]json.RawMessage
	if err := json.Unmarshal(raw, &result); err != nil {
		t.Fatalf("unmarshal: %v", err)
	}
	if _, ok := result["stubs"]; !ok {
		t.Fatal("expected 'stubs' key in response")
	}
}

func TestGetStub(t *testing.T) {
	ts := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.Method != "GET" || r.URL.Path != "/stubs/stub-42" {
			t.Errorf("unexpected %s %s", r.Method, r.URL.Path)
		}
		w.WriteHeader(200)
		w.Write([]byte(`{"id":"stub-42","request":{"method":"GET"}}`))
	}))
	defer ts.Close()

	client := NewClient(ts.URL)
	raw, err := client.GetStub(context.Background(), "stub-42")
	if err != nil {
		t.Fatalf("GetStub: %v", err)
	}
	if !strings.Contains(string(raw), "stub-42") {
		t.Fatalf("response does not contain stub id: %s", string(raw))
	}
}

func TestDeleteStub(t *testing.T) {
	ts := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.Method != "DELETE" || r.URL.Path != "/stubs/del-1" {
			t.Errorf("unexpected %s %s", r.Method, r.URL.Path)
		}
		w.WriteHeader(204)
	}))
	defer ts.Close()

	client := NewClient(ts.URL)
	err := client.DeleteStub(context.Background(), "del-1")
	if err != nil {
		t.Fatalf("DeleteStub: %v", err)
	}
}

func TestBatchCreateStubs(t *testing.T) {
	ts := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.Method != "POST" || r.URL.Path != "/stubs/batch" {
			t.Errorf("unexpected %s %s", r.Method, r.URL.Path)
		}
		body, _ := io.ReadAll(r.Body)
		var envelope struct {
			Stubs []json.RawMessage `json:"stubs"`
		}
		if err := json.Unmarshal(body, &envelope); err != nil {
			t.Fatalf("failed to parse request body: %v", err)
		}
		if len(envelope.Stubs) != 2 {
			t.Fatalf("expected 2 stubs, got %d", len(envelope.Stubs))
		}
		w.WriteHeader(200)
		w.Write([]byte(`{"created":2}`))
	}))
	defer ts.Close()

	client := NewClient(ts.URL)
	stubs := []StubMapping{
		{Request: RequestPattern{Method: "GET", URLPath: "/a"}, Response: ResponseDefinition{Status: 200}},
		{Request: RequestPattern{Method: "POST", URLPath: "/b"}, Response: ResponseDefinition{Status: 201}},
	}
	_, err := client.BatchCreateStubs(context.Background(), stubs)
	if err != nil {
		t.Fatalf("BatchCreateStubs: %v", err)
	}
}

func TestBatchDeleteStubs(t *testing.T) {
	ts := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.Method != "POST" || r.URL.Path != "/stubs/batch/delete" {
			t.Errorf("unexpected %s %s", r.Method, r.URL.Path)
		}
		body, _ := io.ReadAll(r.Body)
		var envelope struct {
			IDs []string `json:"ids"`
		}
		if err := json.Unmarshal(body, &envelope); err != nil {
			t.Fatalf("failed to parse request body: %v", err)
		}
		if len(envelope.IDs) != 2 || envelope.IDs[0] != "id-1" || envelope.IDs[1] != "id-2" {
			t.Fatalf("unexpected ids: %v", envelope.IDs)
		}
		w.WriteHeader(200)
		w.Write([]byte(`{}`))
	}))
	defer ts.Close()

	client := NewClient(ts.URL)
	err := client.BatchDeleteStubs(context.Background(), []string{"id-1", "id-2"})
	if err != nil {
		t.Fatalf("BatchDeleteStubs: %v", err)
	}
}

// --- Journal ---

func TestGetJournal(t *testing.T) {
	ts := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.Method != "GET" || r.URL.Path != "/journal" {
			t.Errorf("unexpected %s %s", r.Method, r.URL.Path)
		}
		w.WriteHeader(200)
		w.Write([]byte(`{"entries":[{"id":"j1"}]}`))
	}))
	defer ts.Close()

	client := NewClient(ts.URL)
	raw, err := client.GetJournal(context.Background())
	if err != nil {
		t.Fatalf("GetJournal: %v", err)
	}
	if !strings.Contains(string(raw), "entries") {
		t.Fatalf("expected 'entries' in response: %s", string(raw))
	}
}

func TestGetJournalCount(t *testing.T) {
	ts := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.Method != "GET" || r.URL.Path != "/journal/count" {
			t.Errorf("unexpected %s %s", r.Method, r.URL.Path)
		}
		w.WriteHeader(200)
		w.Write([]byte(`{"count":42}`))
	}))
	defer ts.Close()

	client := NewClient(ts.URL)
	raw, err := client.GetJournalCount(context.Background())
	if err != nil {
		t.Fatalf("GetJournalCount: %v", err)
	}
	var result map[string]int
	if err := json.Unmarshal(raw, &result); err != nil {
		t.Fatalf("unmarshal: %v", err)
	}
	if result["count"] != 42 {
		t.Fatalf("expected count=42, got %d", result["count"])
	}
}

func TestGetJournalEntry(t *testing.T) {
	ts := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.Method != "GET" || r.URL.Path != "/journal/entry-99" {
			t.Errorf("unexpected %s %s", r.Method, r.URL.Path)
		}
		w.WriteHeader(200)
		w.Write([]byte(`{"id":"entry-99","request":{"method":"POST"}}`))
	}))
	defer ts.Close()

	client := NewClient(ts.URL)
	raw, err := client.GetJournalEntry(context.Background(), "entry-99")
	if err != nil {
		t.Fatalf("GetJournalEntry: %v", err)
	}
	if !strings.Contains(string(raw), "entry-99") {
		t.Fatalf("response does not contain entry id: %s", string(raw))
	}
}

func TestClearJournal(t *testing.T) {
	ts := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.Method != "DELETE" || r.URL.Path != "/journal" {
			t.Errorf("unexpected %s %s", r.Method, r.URL.Path)
		}
		w.WriteHeader(204)
	}))
	defer ts.Close()

	client := NewClient(ts.URL)
	err := client.ClearJournal(context.Background())
	if err != nil {
		t.Fatalf("ClearJournal: %v", err)
	}
}

// --- Scenarios ---

func TestGetScenarios(t *testing.T) {
	ts := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.Method != "GET" || r.URL.Path != "/scenarios" {
			t.Errorf("unexpected %s %s", r.Method, r.URL.Path)
		}
		w.WriteHeader(200)
		w.Write([]byte(`{"scenarios":[{"name":"login-flow","state":"Started"}]}`))
	}))
	defer ts.Close()

	client := NewClient(ts.URL)
	raw, err := client.GetScenarios(context.Background())
	if err != nil {
		t.Fatalf("GetScenarios: %v", err)
	}
	if !strings.Contains(string(raw), "login-flow") {
		t.Fatalf("expected scenario name in response: %s", string(raw))
	}
}

func TestResetScenarios(t *testing.T) {
	ts := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.Method != "POST" || r.URL.Path != "/scenarios/reset" {
			t.Errorf("unexpected %s %s", r.Method, r.URL.Path)
		}
		w.WriteHeader(200)
		w.Write([]byte(`{}`))
	}))
	defer ts.Close()

	client := NewClient(ts.URL)
	err := client.ResetScenarios(context.Background())
	if err != nil {
		t.Fatalf("ResetScenarios: %v", err)
	}
}

func TestResetScenario(t *testing.T) {
	var capturedPath string
	ts := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		capturedPath = r.URL.RequestURI()
		if r.Method != "POST" {
			t.Errorf("unexpected method %s", r.Method)
		}
		w.WriteHeader(200)
		w.Write([]byte(`{}`))
	}))
	defer ts.Close()

	client := NewClient(ts.URL)
	// Use a name with spaces to verify URL encoding
	err := client.ResetScenario(context.Background(), "my scenario")
	if err != nil {
		t.Fatalf("ResetScenario: %v", err)
	}
	expected := "/scenarios/my%20scenario/reset"
	if capturedPath != expected {
		t.Fatalf("expected path %q, got %q", expected, capturedPath)
	}
}

// --- OpenAPI ---

func TestImportOpenAPI(t *testing.T) {
	t.Run("JSON spec", func(t *testing.T) {
		var capturedContentType string
		ts := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
			if r.Method != "POST" || r.URL.Path != "/openapi/import" {
				t.Errorf("unexpected %s %s", r.Method, r.URL.Path)
			}
			capturedContentType = r.Header.Get("Content-Type")
			w.WriteHeader(200)
			w.Write([]byte(`{}`))
		}))
		defer ts.Close()

		client := NewClient(ts.URL)
		err := client.ImportOpenAPI(context.Background(), `{"openapi":"3.0.0"}`)
		if err != nil {
			t.Fatalf("ImportOpenAPI JSON: %v", err)
		}
		if capturedContentType != "application/json" {
			t.Fatalf("expected content-type application/json, got %q", capturedContentType)
		}
	})

	t.Run("YAML spec", func(t *testing.T) {
		var capturedContentType string
		ts := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
			capturedContentType = r.Header.Get("Content-Type")
			w.WriteHeader(200)
			w.Write([]byte(`{}`))
		}))
		defer ts.Close()

		client := NewClient(ts.URL)
		err := client.ImportOpenAPI(context.Background(), "openapi: '3.0.0'\ninfo:\n  title: Test")
		if err != nil {
			t.Fatalf("ImportOpenAPI YAML: %v", err)
		}
		if capturedContentType != "application/json" {
			t.Fatalf("expected content-type application/json, got %q", capturedContentType)
		}
	})
}

// --- System ---

func TestHealth(t *testing.T) {
	ts := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.Method != "GET" || r.URL.Path != "/health" {
			t.Errorf("unexpected %s %s", r.Method, r.URL.Path)
		}
		w.WriteHeader(200)
		w.Write([]byte(`{"status":"healthy"}`))
	}))
	defer ts.Close()

	client := NewClient(ts.URL)
	raw, err := client.Health(context.Background())
	if err != nil {
		t.Fatalf("Health: %v", err)
	}
	var result map[string]string
	if err := json.Unmarshal(raw, &result); err != nil {
		t.Fatalf("unmarshal: %v", err)
	}
	if result["status"] != "healthy" {
		t.Fatalf("expected status=healthy, got %q", result["status"])
	}
}

func TestVersion(t *testing.T) {
	ts := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.Method != "GET" || r.URL.Path != "/version" {
			t.Errorf("unexpected %s %s", r.Method, r.URL.Path)
		}
		w.WriteHeader(200)
		w.Write([]byte(`{"name":"MockPilot","version":"1.0.0"}`))
	}))
	defer ts.Close()

	client := NewClient(ts.URL)
	raw, err := client.Version(context.Background())
	if err != nil {
		t.Fatalf("Version: %v", err)
	}
	var result map[string]string
	if err := json.Unmarshal(raw, &result); err != nil {
		t.Fatalf("unmarshal: %v", err)
	}
	if result["name"] != "MockPilot" {
		t.Fatalf("expected name=MockPilot, got %q", result["name"])
	}
}

func TestReset(t *testing.T) {
	ts := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.Method != "POST" || r.URL.Path != "/reset" {
			t.Errorf("unexpected %s %s", r.Method, r.URL.Path)
		}
		if r.URL.Query().Get("confirm") != "true" {
			t.Errorf("expected confirm=true query param, got %q", r.URL.RawQuery)
		}
		w.WriteHeader(200)
		w.Write([]byte(`{}`))
	}))
	defer ts.Close()

	client := NewClient(ts.URL)
	err := client.Reset(context.Background())
	if err != nil {
		t.Fatalf("Reset: %v", err)
	}
}

// --- Error handling ---

func TestErrorOn500(t *testing.T) {
	ts := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		w.WriteHeader(500)
		w.Write([]byte(`{"error":"internal server error"}`))
	}))
	defer ts.Close()

	client := NewClient(ts.URL)
	_, err := client.ListStubs(context.Background())
	if err == nil {
		t.Fatal("expected error on 500 response, got nil")
	}
	if !strings.Contains(err.Error(), "500") {
		t.Fatalf("error should mention status code 500: %v", err)
	}
}

func TestErrorOn404(t *testing.T) {
	ts := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		w.WriteHeader(404)
		w.Write([]byte(`{"error":"not found"}`))
	}))
	defer ts.Close()

	client := NewClient(ts.URL)
	_, err := client.GetStub(context.Background(), "nonexistent")
	if err == nil {
		t.Fatal("expected error on 404 response, got nil")
	}
	if !strings.Contains(err.Error(), "404") {
		t.Fatalf("error should mention status code 404: %v", err)
	}
}

// --- Serialization ---

func TestStubForSendsCorrectJSON(t *testing.T) {
	var capturedBody []byte
	ts := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		capturedBody, _ = io.ReadAll(r.Body)
		w.WriteHeader(201)
		w.Write([]byte(`{"id":"x"}`))
	}))
	defer ts.Close()

	client := NewClient(ts.URL)
	stub := StubMapping{
		Name:     "test stub",
		Priority: 5,
		Request: RequestPattern{
			Method:  "POST",
			URLPath: "/api/data",
			Headers: map[string]StringMatcher{
				"Authorization": {EqualTo: "Bearer token"},
			},
			QueryParameters: map[string]StringMatcher{
				"page": {EqualTo: "1"},
			},
			BodyPatterns: []StringMatcher{
				{Contains: "hello"},
			},
		},
		Response: ResponseDefinition{
			Status:                 201,
			Body:                   `{"created":true}`,
			Headers:                map[string]string{"X-Custom": "value"},
			FixedDelayMilliseconds: 100,
		},
		ScenarioName:          "my-scenario",
		RequiredScenarioState: "Started",
		NewScenarioState:      "Step2",
	}

	_, err := client.StubFor(context.Background(), stub)
	if err != nil {
		t.Fatalf("StubFor: %v", err)
	}

	var parsed map[string]json.RawMessage
	if err := json.Unmarshal(capturedBody, &parsed); err != nil {
		t.Fatalf("failed to parse captured body: %v", err)
	}

	requiredFields := []string{"name", "priority", "request", "response", "scenario"}
	for _, field := range requiredFields {
		if _, ok := parsed[field]; !ok {
			t.Errorf("missing field %q in request body", field)
		}
	}

	// Verify request sub-fields
	var req map[string]json.RawMessage
	if err := json.Unmarshal(parsed["request"], &req); err != nil {
		t.Fatalf("failed to parse request field: %v", err)
	}
	for _, field := range []string{"method", "url", "headers", "queryParams", "bodyPatterns"} {
		if _, ok := req[field]; !ok {
			t.Errorf("missing request field %q", field)
		}
	}
}

func TestStubMappingJSONRoundtrip(t *testing.T) {
	original := StubMapping{
		Name:     "roundtrip test",
		Priority: 3,
		Request: RequestPattern{
			Method:         "PUT",
			URLPath:        "/api/items/1",
			URLPathPattern: "/api/items/\\d+",
			Headers: map[string]StringMatcher{
				"Content-Type": {EqualTo: "application/json"},
			},
			QueryParameters: map[string]StringMatcher{
				"verbose": {EqualTo: "true"},
			},
			BodyPatterns: []StringMatcher{
				{MatchesJSONPath: "$.name"},
				{EqualToJSON: `{"name":"test"}`},
			},
		},
		Response: ResponseDefinition{
			Status:                 200,
			Body:                   `{"updated":true}`,
			BodyFileName:           "response.json",
			Headers:                map[string]string{"X-Trace": "abc"},
			FixedDelayMilliseconds: 50,
			Fault:                  "CONNECTION_RESET_BY_PEER",
		},
		ScenarioName:          "update-flow",
		RequiredScenarioState: "Created",
		NewScenarioState:      "Updated",
	}

	data, err := json.Marshal(original)
	if err != nil {
		t.Fatalf("marshal: %v", err)
	}

	var restored StubMapping
	if err := json.Unmarshal(data, &restored); err != nil {
		t.Fatalf("unmarshal: %v", err)
	}

	// Verify all top-level fields
	if restored.Name != original.Name {
		t.Errorf("Name: got %q, want %q", restored.Name, original.Name)
	}
	if restored.Priority != original.Priority {
		t.Errorf("Priority: got %d, want %d", restored.Priority, original.Priority)
	}
	if restored.ScenarioName != original.ScenarioName {
		t.Errorf("ScenarioName: got %q, want %q", restored.ScenarioName, original.ScenarioName)
	}
	if restored.RequiredScenarioState != original.RequiredScenarioState {
		t.Errorf("RequiredScenarioState: got %q, want %q", restored.RequiredScenarioState, original.RequiredScenarioState)
	}
	if restored.NewScenarioState != original.NewScenarioState {
		t.Errorf("NewScenarioState: got %q, want %q", restored.NewScenarioState, original.NewScenarioState)
	}

	// Verify request fields
	if restored.Request.Method != original.Request.Method {
		t.Errorf("Request.Method: got %q, want %q", restored.Request.Method, original.Request.Method)
	}
	if restored.Request.URLPath != original.Request.URLPath {
		t.Errorf("Request.URLPath: got %q, want %q", restored.Request.URLPath, original.Request.URLPath)
	}
	if restored.Request.URLPathPattern != original.Request.URLPathPattern {
		t.Errorf("Request.URLPathPattern: got %q, want %q", restored.Request.URLPathPattern, original.Request.URLPathPattern)
	}
	if len(restored.Request.Headers) != len(original.Request.Headers) {
		t.Errorf("Request.Headers length: got %d, want %d", len(restored.Request.Headers), len(original.Request.Headers))
	}
	if len(restored.Request.QueryParameters) != len(original.Request.QueryParameters) {
		t.Errorf("Request.QueryParameters length: got %d, want %d", len(restored.Request.QueryParameters), len(original.Request.QueryParameters))
	}
	if len(restored.Request.BodyPatterns) != len(original.Request.BodyPatterns) {
		t.Errorf("Request.BodyPatterns length: got %d, want %d", len(restored.Request.BodyPatterns), len(original.Request.BodyPatterns))
	}

	// Verify response fields
	if restored.Response.Status != original.Response.Status {
		t.Errorf("Response.Status: got %d, want %d", restored.Response.Status, original.Response.Status)
	}
	if restored.Response.Body != original.Response.Body {
		t.Errorf("Response.Body: got %q, want %q", restored.Response.Body, original.Response.Body)
	}
	if restored.Response.BodyFileName != original.Response.BodyFileName {
		t.Errorf("Response.BodyFileName: got %q, want %q", restored.Response.BodyFileName, original.Response.BodyFileName)
	}
	if restored.Response.FixedDelayMilliseconds != original.Response.FixedDelayMilliseconds {
		t.Errorf("Response.FixedDelayMilliseconds: got %d, want %d", restored.Response.FixedDelayMilliseconds, original.Response.FixedDelayMilliseconds)
	}
	if restored.Response.Fault != original.Response.Fault {
		t.Errorf("Response.Fault: got %q, want %q", restored.Response.Fault, original.Response.Fault)
	}
}

// --- Misc ---

func TestNewClientTrimsTrailingSlash(t *testing.T) {
	client := NewClient("http://localhost:8081/")
	if strings.HasSuffix(client.baseURL, "/") {
		t.Fatalf("baseURL should not end with slash: %q", client.baseURL)
	}
	if client.baseURL != "http://localhost:8081" {
		t.Fatalf("expected %q, got %q", "http://localhost:8081", client.baseURL)
	}

	// Also test without trailing slash (no-op)
	client2 := NewClient("http://localhost:8081")
	if client2.baseURL != "http://localhost:8081" {
		t.Fatalf("expected %q, got %q", "http://localhost:8081", client2.baseURL)
	}
}
