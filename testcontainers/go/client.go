package mockpilot

import (
	"bytes"
	"context"
	"encoding/json"
	"fmt"
	"io"
	"net/http"
	"net/url"
	"strings"
	"time"
)

// StringMatcher defines a pattern matcher for request matching.
type StringMatcher struct {
	Type            string      `json:"type,omitempty"`
	Value           interface{} `json:"value,omitempty"`
	EqualTo         string      `json:"equalTo,omitempty"`
	Matches         string      `json:"matches,omitempty"`
	Contains        string      `json:"contains,omitempty"`
	EqualToJSON     string      `json:"equalToJson,omitempty"`
	MatchesJSONPath string      `json:"matchesJsonPath,omitempty"`
}

// RequestPattern defines what requests a stub should match.
type RequestPattern struct {
	Method          string                   `json:"method,omitempty"`
	URLPath         string                   `json:"urlPath,omitempty"`
	URLPathPattern  string                   `json:"urlPathPattern,omitempty"`
	URLPattern      string                   `json:"urlPattern,omitempty"`
	Headers         map[string]StringMatcher `json:"headers,omitempty"`
	QueryParameters map[string]StringMatcher `json:"queryParameters,omitempty"`
	BodyPatterns    []StringMatcher          `json:"bodyPatterns,omitempty"`
}

// ResponseDefinition defines the response a stub should return.
type ResponseDefinition struct {
	JSONBody               interface{}       `json:"jsonBody,omitempty"`
	Status                 int               `json:"status,omitempty"`
	Body                   string            `json:"body,omitempty"`
	BodyFileName           string            `json:"bodyFileName,omitempty"`
	Headers                map[string]string `json:"headers,omitempty"`
	FixedDelayMilliseconds int               `json:"fixedDelayMilliseconds,omitempty"`
	Fault                  string            `json:"fault,omitempty"`
}

// StubMapping represents a complete stub definition.
type StubMapping struct {
	Name                  string             `json:"name,omitempty"`
	Priority              int                `json:"priority,omitempty"`
	Request               RequestPattern     `json:"request"`
	Response              ResponseDefinition `json:"response"`
	ScenarioName          string             `json:"scenarioName,omitempty"`
	RequiredScenarioState string             `json:"requiredScenarioState,omitempty"`
	NewScenarioState      string             `json:"newScenarioState,omitempty"`
}

// stubCreatedResponse is the response from creating a stub.
type stubCreatedResponse struct {
	ID string `json:"id"`
}

// Client is an HTTP client for the MockPilot admin API.
type Client struct {
	apiKey     string
	baseURL    string
	httpClient *http.Client
}

// NewClient creates a new admin API client.
func NewClient(adminURL string) *Client {
	return &Client{
		baseURL: strings.TrimRight(adminURL, "/"),
		httpClient: &http.Client{
			Timeout: 10 * time.Second,
		},
	}
}

// WithAPIKey configures authentication before using the client.
func (c *Client) WithAPIKey(key string) *Client { c.apiKey = key; return c }

// StubFor registers a stub mapping. Returns the assigned stub ID.
func (c *Client) StubFor(ctx context.Context, stub StubMapping) (string, error) {
	wire, err := canonicalStub(stub)
	if err != nil {
		return "", err
	}
	body, err := c.postJSON(ctx, "/stubs", wire)
	if err != nil {
		return "", err
	}
	var resp stubCreatedResponse
	if err := json.Unmarshal(body, &resp); err != nil {
		return string(body), nil
	}
	return resp.ID, nil
}

// ListStubs retrieves all registered stubs.
func (c *Client) ListStubs(ctx context.Context) (json.RawMessage, error) {
	return c.get(ctx, "/stubs")
}

// GetStub retrieves a single stub by ID.
func (c *Client) GetStub(ctx context.Context, id string) (json.RawMessage, error) {
	return c.get(ctx, "/stubs/"+id)
}

// DeleteStub deletes a single stub by ID.
func (c *Client) DeleteStub(ctx context.Context, id string) error {
	_, err := c.doDelete(ctx, "/stubs/"+id)
	return err
}

// BatchCreateStubs creates multiple stubs in a single batch.
func (c *Client) BatchCreateStubs(ctx context.Context, stubs []StubMapping) (json.RawMessage, error) {
	wire := make([]map[string]interface{}, 0, len(stubs))
	for _, stub := range stubs {
		normalized, err := canonicalStub(stub)
		if err != nil {
			return nil, err
		}
		wire = append(wire, normalized)
	}
	return c.postJSON(ctx, "/stubs/batch", map[string]interface{}{"stubs": wire})
}

// BatchDeleteStubs deletes multiple stubs by ID.
func (c *Client) BatchDeleteStubs(ctx context.Context, ids []string) error {
	if ids == nil {
		ids = []string{}
	}
	_, err := c.postJSON(ctx, "/stubs/batch/delete", map[string]interface{}{"ids": ids})
	return err
}

// GetJournal retrieves all journal entries.
func (c *Client) GetJournal(ctx context.Context) (json.RawMessage, error) {
	return c.get(ctx, "/journal")
}

// GetJournalCount returns the journal entry count.
func (c *Client) GetJournalCount(ctx context.Context) (json.RawMessage, error) {
	return c.get(ctx, "/journal/count")
}

// GetJournalEntry retrieves a single journal entry by ID.
func (c *Client) GetJournalEntry(ctx context.Context, id string) (json.RawMessage, error) {
	return c.get(ctx, "/journal/"+id)
}

// ClearJournal deletes all journal entries.
func (c *Client) ClearJournal(ctx context.Context) error {
	_, err := c.doDelete(ctx, "/journal")
	return err
}

// GetScenarios lists all scenarios.
func (c *Client) GetScenarios(ctx context.Context) (json.RawMessage, error) {
	return c.get(ctx, "/scenarios")
}

// ResetScenarios resets all scenarios to their initial state.
func (c *Client) ResetScenarios(ctx context.Context) error {
	_, err := c.postJSON(ctx, "/scenarios/reset", struct{}{})
	return err
}

// ResetScenario resets a specific scenario by name.
func (c *Client) ResetScenario(ctx context.Context, name string) error {
	_, err := c.postJSON(ctx, "/scenarios/"+url.PathEscape(name)+"/reset", struct{}{})
	return err
}

// ImportOpenAPI imports an OpenAPI spec to auto-generate stubs.
func (c *Client) ImportOpenAPI(ctx context.Context, spec string) error {
	_, err := c.postJSON(ctx, "/openapi/import", map[string]interface{}{"spec": spec})
	return err
}

// Health checks the server health.
func (c *Client) Health(ctx context.Context) (json.RawMessage, error) {
	return c.get(ctx, "/health")
}

// Version returns the server version.
func (c *Client) Version(ctx context.Context) (json.RawMessage, error) {
	return c.get(ctx, "/version")
}

// Reset resets all stubs, journal, and scenarios.
func (c *Client) Reset(ctx context.Context) error {
	// The server requires explicit confirmation on this destructive endpoint.
	_, err := c.postJSON(ctx, "/reset?confirm=true", struct{}{})
	return err
}

// ---- Internal HTTP helpers ----

func (c *Client) get(ctx context.Context, path string) (json.RawMessage, error) {
	req, err := http.NewRequestWithContext(ctx, http.MethodGet, c.baseURL+path, nil)
	if err != nil {
		return nil, fmt.Errorf("failed to create request: %w", err)
	}
	return c.execute(req)
}

func (c *Client) postJSON(ctx context.Context, path string, data interface{}) (json.RawMessage, error) {
	body, err := json.Marshal(data)
	if err != nil {
		return nil, fmt.Errorf("failed to marshal JSON: %w", err)
	}
	return c.postRaw(ctx, path, body, "application/json")
}

func (c *Client) postRaw(ctx context.Context, path string, body []byte, contentType string) (json.RawMessage, error) {
	req, err := http.NewRequestWithContext(ctx, http.MethodPost, c.baseURL+path, bytes.NewReader(body))
	if err != nil {
		return nil, fmt.Errorf("failed to create request: %w", err)
	}
	req.Header.Set("Content-Type", contentType)
	return c.execute(req)
}

func (c *Client) doDelete(ctx context.Context, path string) (json.RawMessage, error) {
	req, err := http.NewRequestWithContext(ctx, http.MethodDelete, c.baseURL+path, nil)
	if err != nil {
		return nil, fmt.Errorf("failed to create request: %w", err)
	}
	return c.execute(req)
}

func (c *Client) execute(req *http.Request) (json.RawMessage, error) {
	if c.apiKey != "" {
		req.Header.Set("X-API-Key", c.apiKey)
	}
	resp, err := c.httpClient.Do(req)
	if err != nil {
		return nil, fmt.Errorf("failed to communicate with MockPilot admin API: %w", err)
	}
	defer resp.Body.Close()

	body, err := io.ReadAll(resp.Body)
	if err != nil {
		return nil, fmt.Errorf("failed to read response body: %w", err)
	}

	if resp.StatusCode < 200 || resp.StatusCode >= 300 {
		return nil, fmt.Errorf(
			"MockPilot admin API returned %d for %s %s: %s",
			resp.StatusCode, req.Method, req.URL.Path, string(body),
		)
	}

	return json.RawMessage(body), nil
}
