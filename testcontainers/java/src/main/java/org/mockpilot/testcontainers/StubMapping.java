package org.mockpilot.testcontainers;

import java.util.HashMap;
import java.util.LinkedHashMap;
import java.util.Map;

/**
 * Represents a MockPilot stub mapping definition.
 *
 * <p>Use the {@link #builder()} method to construct instances fluently:</p>
 * <pre>{@code
 * StubMapping stub = StubMapping.builder()
 *     .method("POST")
 *     .urlPath("/api/users")
 *     .withRequestHeader("Content-Type", "application/json")
 *     .withRequestBodyEqualToJson("{\"name\": \"Alice\"}")
 *     .status(201)
 *     .body("{\"id\": 1, \"name\": \"Alice\"}")
 *     .withResponseHeader("Content-Type", "application/json")
 *     .build();
 * }</pre>
 */
public class StubMapping {

    private final String name;
    private final int priority;
    private final Map<String, Object> request;
    private final Map<String, Object> response;
    private final Map<String, Object> scenarioConfig;

    private StubMapping(Builder builder) {
        this.name = builder.name;
        this.priority = builder.priority;
        this.request = builder.request;
        this.response = builder.response;
        this.scenarioConfig = builder.scenarioConfig;
    }

    /**
     * Creates a new builder for constructing a StubMapping.
     *
     * @return a new builder instance
     */
    public static Builder builder() {
        return new Builder();
    }

    /**
     * Converts this stub mapping into the request body format expected by the MockPilot admin API.
     *
     * @return a map representing the JSON request body
     */
    public Map<String, Object> toRequestBody() {
        Map<String, Object> body = new LinkedHashMap<>();
        if (name != null) {
            body.put("name", name);
        }
        if (priority > 0) {
            body.put("priority", priority);
        }
        body.put("request", request);
        body.put("response", response);
        if (!scenarioConfig.isEmpty()) {
            body.putAll(scenarioConfig);
        }
        return body;
    }

    public String getName() {
        return name;
    }

    public int getPriority() {
        return priority;
    }

    public Map<String, Object> getRequest() {
        return request;
    }

    public Map<String, Object> getResponse() {
        return response;
    }

    /**
     * Fluent builder for {@link StubMapping}.
     */
    public static class Builder {
        private String name;
        private int priority;
        private final Map<String, Object> request = new LinkedHashMap<>();
        private final Map<String, Object> response = new LinkedHashMap<>();
        private final Map<String, Object> scenarioConfig = new LinkedHashMap<>();
        private final Map<String, Object> requestHeaders = new LinkedHashMap<>();
        private final Map<String, Object> requestQueryParams = new LinkedHashMap<>();
        private final Map<String, String> responseHeaders = new LinkedHashMap<>();

        /**
         * Sets the stub name (optional, for documentation purposes).
         *
         * @param name the stub name
         * @return this builder
         */
        public Builder name(String name) {
            this.name = name;
            return this;
        }

        /**
         * Sets the stub priority. Lower values match first.
         *
         * @param priority the priority value
         * @return this builder
         */
        public Builder priority(int priority) {
            this.priority = priority;
            return this;
        }

        // ---- Request matching ----

        /**
         * Sets the HTTP method to match.
         *
         * @param method the method (GET, POST, PUT, DELETE, etc.)
         * @return this builder
         */
        public Builder method(String method) {
            request.put("method", method.toUpperCase());
            return this;
        }

        /**
         * Sets an exact URL path to match.
         *
         * @param path the URL path (e.g. "/api/users")
         * @return this builder
         */
        public Builder urlPath(String path) {
            request.put("urlPath", path);
            return this;
        }

        /**
         * Sets a URL path pattern (regex) to match.
         *
         * @param pattern the regex pattern
         * @return this builder
         */
        public Builder urlPathPattern(String pattern) {
            request.put("urlPathPattern", pattern);
            return this;
        }

        /**
         * Sets a full URL pattern (including query string) to match.
         *
         * @param pattern the regex pattern
         * @return this builder
         */
        public Builder urlPattern(String pattern) {
            request.put("urlPattern", pattern);
            return this;
        }

        /**
         * Adds a request header match using exact equality.
         *
         * @param headerName the header name
         * @param value the expected value
         * @return this builder
         */
        public Builder withRequestHeader(String headerName, String value) {
            Map<String, String> matcher = new HashMap<>();
            matcher.put("equalTo", value);
            requestHeaders.put(headerName, matcher);
            return this;
        }

        /**
         * Adds a request header match using a pattern matcher.
         *
         * @param headerName the header name
         * @param matcherType the matcher type (e.g. "equalTo", "matches", "contains")
         * @param value the pattern value
         * @return this builder
         */
        public Builder withRequestHeader(String headerName, String matcherType, String value) {
            Map<String, String> matcher = new HashMap<>();
            matcher.put(matcherType, value);
            requestHeaders.put(headerName, matcher);
            return this;
        }

        /**
         * Adds a query parameter match using exact equality.
         *
         * @param paramName the query parameter name
         * @param value the expected value
         * @return this builder
         */
        public Builder withQueryParam(String paramName, String value) {
            Map<String, String> matcher = new HashMap<>();
            matcher.put("equalTo", value);
            requestQueryParams.put(paramName, matcher);
            return this;
        }

        /**
         * Adds a query parameter match using a pattern matcher.
         *
         * @param paramName the query parameter name
         * @param matcherType the matcher type
         * @param value the pattern value
         * @return this builder
         */
        public Builder withQueryParam(String paramName, String matcherType, String value) {
            Map<String, String> matcher = new HashMap<>();
            matcher.put(matcherType, value);
            requestQueryParams.put(paramName, matcher);
            return this;
        }

        /**
         * Sets a request body matcher for exact JSON equality.
         *
         * @param json the expected JSON body
         * @return this builder
         */
        public Builder withRequestBodyEqualToJson(String json) {
            Map<String, String> bodyPattern = new LinkedHashMap<>();
            bodyPattern.put("equalToJson", json);
            request.put("bodyPatterns", new Object[]{bodyPattern});
            return this;
        }

        /**
         * Sets a request body matcher for regex matching.
         *
         * @param pattern the regex pattern
         * @return this builder
         */
        public Builder withRequestBodyMatching(String pattern) {
            Map<String, String> bodyPattern = new LinkedHashMap<>();
            bodyPattern.put("matches", pattern);
            request.put("bodyPatterns", new Object[]{bodyPattern});
            return this;
        }

        /**
         * Sets a request body matcher using JSONPath.
         *
         * @param jsonPath the JSONPath expression
         * @return this builder
         */
        public Builder withRequestBodyMatchingJsonPath(String jsonPath) {
            Map<String, String> bodyPattern = new LinkedHashMap<>();
            bodyPattern.put("matchesJsonPath", jsonPath);
            request.put("bodyPatterns", new Object[]{bodyPattern});
            return this;
        }

        // ---- Response definition ----

        /**
         * Sets the HTTP status code for the response.
         *
         * @param statusCode the status code
         * @return this builder
         */
        public Builder status(int statusCode) {
            response.put("status", statusCode);
            return this;
        }

        /**
         * Sets the response body as a string.
         *
         * @param body the response body
         * @return this builder
         */
        public Builder body(String body) {
            response.put("body", body);
            return this;
        }

        /**
         * Sets the response body as a JSON file reference.
         *
         * @param filename the body file name
         * @return this builder
         */
        public Builder bodyFileName(String filename) {
            response.put("bodyFileName", filename);
            return this;
        }

        /**
         * Adds a response header.
         *
         * @param headerName the header name
         * @param value the header value
         * @return this builder
         */
        public Builder withResponseHeader(String headerName, String value) {
            responseHeaders.put(headerName, value);
            return this;
        }

        /**
         * Sets a fixed delay (in milliseconds) before sending the response.
         *
         * @param milliseconds the delay
         * @return this builder
         */
        public Builder withFixedDelay(int milliseconds) {
            response.put("fixedDelayMilliseconds", milliseconds);
            return this;
        }

        /**
         * Sets a fault to inject instead of a normal response.
         *
         * @param fault the fault type (e.g. "CONNECTION_RESET_BY_PEER", "EMPTY_RESPONSE")
         * @return this builder
         */
        public Builder withFault(String fault) {
            response.put("fault", fault);
            return this;
        }

        // ---- Scenarios ----

        /**
         * Sets the scenario name for stateful behavior.
         *
         * @param scenarioName the scenario name
         * @return this builder
         */
        public Builder inScenario(String scenarioName) {
            scenarioConfig.put("scenarioName", scenarioName);
            return this;
        }

        /**
         * Sets the required scenario state for this stub to match.
         *
         * @param state the required state
         * @return this builder
         */
        public Builder whenScenarioStateIs(String state) {
            scenarioConfig.put("requiredScenarioState", state);
            return this;
        }

        /**
         * Sets the new scenario state after this stub matches.
         *
         * @param state the new state
         * @return this builder
         */
        public Builder willSetStateTo(String state) {
            scenarioConfig.put("newScenarioState", state);
            return this;
        }

        /**
         * Builds the {@link StubMapping}.
         *
         * @return the constructed stub mapping
         */
        public StubMapping build() {
            if (!requestHeaders.isEmpty()) {
                request.put("headers", new LinkedHashMap<>(requestHeaders));
            }
            if (!requestQueryParams.isEmpty()) {
                request.put("queryParameters", new LinkedHashMap<>(requestQueryParams));
            }
            if (!response.containsKey("status")) {
                response.put("status", 200);
            }
            if (!responseHeaders.isEmpty()) {
                response.put("headers", new LinkedHashMap<>(responseHeaders));
            }
            return new StubMapping(this);
        }
    }
}
