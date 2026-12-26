package org.mockpilot.testcontainers;

import com.fasterxml.jackson.core.JsonProcessingException;
import com.fasterxml.jackson.databind.JsonNode;
import com.fasterxml.jackson.databind.ObjectMapper;
import okhttp3.MediaType;
import okhttp3.OkHttpClient;
import okhttp3.Request;
import okhttp3.RequestBody;
import okhttp3.Response;

import java.io.IOException;
import java.time.Duration;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;

/**
 * HTTP client for the MockPilot admin API.
 *
 * <p>Provides methods for managing stubs, querying the journal, controlling scenarios,
 * importing OpenAPI specs, and resetting server state.</p>
 */
public class MockPilotClient {

    private static final MediaType JSON = MediaType.get("application/json; charset=utf-8");
    private static final MediaType YAML = MediaType.get("application/x-yaml; charset=utf-8");

    private final String baseUrl;
    private final String apiKey;
    private final OkHttpClient httpClient;
    private final ObjectMapper objectMapper;

    /**
     * Creates a client targeting the given admin base URL.
     *
     * @param adminUrl the MockPilot admin URL (e.g. {@code http://localhost:8081})
     */
    public MockPilotClient(String adminUrl) {
        this(adminUrl, null);
    }

    public MockPilotClient(String adminUrl, String apiKey) {
        this.apiKey = apiKey;
        this.baseUrl = adminUrl.endsWith("/") ? adminUrl.substring(0, adminUrl.length() - 1) : adminUrl;
        this.httpClient = new OkHttpClient.Builder()
                .connectTimeout(Duration.ofSeconds(5))
                .readTimeout(Duration.ofSeconds(10))
                .writeTimeout(Duration.ofSeconds(10))
                .build();
        this.objectMapper = new ObjectMapper();
    }

    // ---- Stubs ----

    /**
     * Registers a stub mapping. Returns the assigned stub ID.
     *
     * @param stub the stub mapping
     * @return the stub ID
     * @throws MockPilotClientException on failure
     */
    public String stubFor(StubMapping stub) {
        String json = toJson(stub.toRequestBody());
        String responseBody = post("/stubs", json);
        try {
            JsonNode node = objectMapper.readTree(responseBody);
            if (node.has("id")) {
                return node.get("id").asText();
            }
            return responseBody;
        } catch (JsonProcessingException e) {
            return responseBody;
        }
    }

    /**
     * Retrieves all registered stubs.
     *
     * @return the raw JSON response listing all stubs
     * @throws MockPilotClientException on failure
     */
    public String listStubs() {
        return get("/stubs");
    }

    /**
     * Retrieves a single stub by ID.
     *
     * @param id the stub ID
     * @return the raw JSON response for the stub
     * @throws MockPilotClientException on failure
     */
    public String getStub(String id) {
        return get("/stubs/" + id);
    }

    /**
     * Deletes a single stub by ID.
     *
     * @param id the stub ID
     * @throws MockPilotClientException on failure
     */
    public void deleteStub(String id) {
        delete("/stubs/" + id);
    }

    /**
     * Creates multiple stubs in a single batch request.
     *
     * @param stubs the list of stub mappings
     * @return the raw JSON response
     * @throws MockPilotClientException on failure
     */
    public String batchCreateStubs(List<StubMapping> stubs) {
        List<Object> bodies = new ArrayList<>();
        for (StubMapping s : stubs) {
            bodies.add(s.toRequestBody());
        }
        return post("/stubs/batch", toJson(Map.of("stubs", bodies)));
    }

    /**
     * Deletes multiple stubs by ID in a single batch request.
     *
     * @param ids the stub IDs to delete
     * @throws MockPilotClientException on failure
     */
    public void batchDeleteStubs(List<String> ids) {
        post("/stubs/batch/delete", toJson(Map.of("ids", ids)));
    }

    // ---- Journal ----

    /**
     * Retrieves all journal (request log) entries.
     *
     * @return the raw JSON response
     * @throws MockPilotClientException on failure
     */
    public String getJournal() {
        return get("/journal");
    }

    /**
     * Returns the count of journal entries.
     *
     * @return the raw JSON response containing the count
     * @throws MockPilotClientException on failure
     */
    public String getJournalCount() {
        return get("/journal/count");
    }

    /**
     * Retrieves a single journal entry by ID.
     *
     * @param id the journal entry ID
     * @return the raw JSON response
     * @throws MockPilotClientException on failure
     */
    public String getJournalEntry(String id) {
        return get("/journal/" + id);
    }

    /**
     * Deletes all journal entries.
     *
     * @throws MockPilotClientException on failure
     */
    public void clearJournal() {
        delete("/journal");
    }

    // ---- Scenarios ----

    /**
     * Lists all scenarios.
     *
     * @return the raw JSON response
     * @throws MockPilotClientException on failure
     */
    public String getScenarios() {
        return get("/scenarios");
    }

    /**
     * Resets all scenarios to their initial state.
     *
     * @throws MockPilotClientException on failure
     */
    public void resetScenarios() {
        post("/scenarios/reset", "");
    }

    /**
     * Resets a specific scenario by name.
     *
     * @param name the scenario name
     * @throws MockPilotClientException on failure
     */
    public void resetScenario(String name) {
        post("/scenarios/" + name + "/reset", "");
    }

    // ---- OpenAPI ----

    /**
     * Imports an OpenAPI specification to auto-generate stubs.
     *
     * @param spec the OpenAPI spec (JSON or YAML string)
     * @return the raw JSON response
     * @throws MockPilotClientException on failure
     */
    public String importOpenApi(String spec) {
        return post("/openapi/import", toJson(Map.of("spec", spec)));
    }

    // ---- System ----

    /**
     * Checks the server health.
     *
     * @return the raw JSON health response
     * @throws MockPilotClientException on failure
     */
    public String health() {
        return get("/health");
    }

    /**
     * Returns the server version.
     *
     * @return the raw JSON version response
     * @throws MockPilotClientException on failure
     */
    public String version() {
        return get("/version");
    }

    /**
     * Resets all stubs, journal, and scenarios.
     *
     * @throws MockPilotClientException on failure
     */
    public void reset() {
        // The server requires explicit confirmation on this destructive endpoint.
        post("/reset?confirm=true", "");
    }

    // ---- Internal HTTP helpers ----

    private String get(String path) {
        Request request = new Request.Builder()
                .url(baseUrl + path)
                .get()
                .build();
        return execute(request);
    }

    private String post(String path, String json) {
        RequestBody body = RequestBody.create(json.isEmpty() ? "{}" : json, JSON);
        Request request = new Request.Builder()
                .url(baseUrl + path)
                .post(body)
                .build();
        return execute(request);
    }

    private String postRaw(String path, String content, MediaType mediaType) {
        RequestBody body = RequestBody.create(content, mediaType);
        Request request = new Request.Builder()
                .url(baseUrl + path)
                .post(body)
                .build();
        return execute(request);
    }

    private String delete(String path) {
        Request request = new Request.Builder()
                .url(baseUrl + path)
                .delete()
                .build();
        return execute(request);
    }

    private String execute(Request request) {
        if (apiKey != null && !apiKey.isEmpty()) {
            request = request.newBuilder().header("X-API-Key", apiKey).build();
        }
        try (Response response = httpClient.newCall(request).execute()) {
            String responseBody = response.body() != null ? response.body().string() : "";
            if (!response.isSuccessful()) {
                throw new MockPilotClientException(
                        String.format("MockPilot admin API returned %d for %s %s: %s",
                                response.code(), request.method(), request.url(), responseBody));
            }
            return responseBody;
        } catch (IOException e) {
            throw new MockPilotClientException(
                    "Failed to communicate with MockPilot admin API at " + request.url(), e);
        }
    }

    private String toJson(Object obj) {
        try {
            return objectMapper.writeValueAsString(obj);
        } catch (JsonProcessingException e) {
            throw new MockPilotClientException("Failed to serialize to JSON", e);
        }
    }
}
