package org.mockpilot.testcontainers;

import com.fasterxml.jackson.databind.ObjectMapper;
import com.fasterxml.jackson.core.JsonProcessingException;
import java.util.List;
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
    private final boolean prioritySet;
    private final Map<String, Object> request;
    private final Map<String, Object> response;
    private final Map<String, Object> scenarioConfig;

    private StubMapping(Builder builder) {
        this.name = builder.name;
        this.priority = builder.priority;
        this.prioritySet = builder.prioritySet;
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
        if (prioritySet) {
            body.put("priority", priority);
        }
        body.put("id", "00000000-0000-0000-0000-000000000000");
        body.put("request", request);
        body.put("response", response);
        if (!scenarioConfig.isEmpty()) {
            body.put("scenario", scenarioConfig);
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
        private boolean prioritySet;
        private final Map<String, Object> request = new LinkedHashMap<>();
        private final Map<String, Object> response = new LinkedHashMap<>();
        private final Map<String, Object> scenarioConfig = new LinkedHashMap<>();
        private final Map<String, Object> requestHeaders = new LinkedHashMap<>();
        private final Map<String, Object> requestQueryParams = new LinkedHashMap<>();
        private final Map<String, Object> responseHeaders = new LinkedHashMap<>();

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
            this.prioritySet = true;
            return this;
        }

        private static Map<String, Object> matcher(String name, String value) {
            Map<String, String> types = Map.of("equalTo", "EqualTo", "matches", "Matches",
                    "contains", "Contains", "equalToJson", "EqualToJson", "matchesJsonPath", "MatchesJsonPath");
            String type = types.get(name);
            if (type == null) throw new IllegalArgumentException("Unsupported matcher: " + name);
            Object content = value;
            if (name.equals("equalToJson")) {
                try {
                    content = Map.of("json", new ObjectMapper().readTree(value),
                            "ignore_extra_elements", false, "ignore_array_order", false);
                } catch (JsonProcessingException e) {
                    throw new IllegalArgumentException("Invalid JSON body matcher", e);
                }
            }
            return Map.of("type", type, "value", content);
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
            request.put("url", Map.of("type", "UrlPath", "value", path));
            return this;
        }

        /**
         * Sets a URL path pattern (regex) to match.
         *
         * @param pattern the regex pattern
         * @return this builder
         */
        public Builder urlPathPattern(String pattern) {
            request.put("url", Map.of("type", "UrlPathRegex", "value", pattern));
            return this;
        }

        /**
         * Sets a full URL pattern (including query string) to match.
         *
         * @param pattern the regex pattern
         * @return this builder
         */
        public Builder urlPattern(String pattern) {
            request.put("url", Map.of("type", "UrlRegex", "value", pattern));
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
            Map<String, Object> matcher = matcher("equalTo", value);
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
            Map<String, Object> matcher = matcher(matcherType, value);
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
            Map<String, Object> matcher = matcher("equalTo", value);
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
            Map<String, Object> matcher = matcher(matcherType, value);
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
            Map<String, Object> bodyPattern = matcher("equalToJson", json);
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
            Map<String, Object> bodyPattern = matcher("matches", pattern);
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
            Map<String, Object> bodyPattern = matcher("matchesJsonPath", jsonPath);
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
            response.put("body", Map.of("type", "Literal", "value", body));
            return this;
        }

        /** Sets a JSON response value using the native tagged body form. */
        public Builder jsonBody(Object value) {
            Map<String, Object> body = new LinkedHashMap<>();
            body.put("type", "Json");
            body.put("value", value);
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
            response.put("body", Map.of("type", "File", "value", filename));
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
            responseHeaders.put(headerName, List.of(value));
            return this;
        }

        /**
         * Sets a fixed delay (in milliseconds) before sending the response.
         *
         * @param milliseconds the delay
         * @return this builder
         */
        public Builder withFixedDelay(int milliseconds) {
            if (milliseconds < 0) throw new IllegalArgumentException("Delay must be nonnegative");
            response.put("delay", Map.of("type", "Fixed", "milliseconds", milliseconds));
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
            scenarioConfig.put("name", scenarioName);
            return this;
        }

        /**
         * Sets the required scenario state for this stub to match.
         *
         * @param state the required state
         * @return this builder
         */
        public Builder whenScenarioStateIs(String state) {
            scenarioConfig.put("requiredState", state);
            return this;
        }

        /**
         * Sets the new scenario state after this stub matches.
         *
         * @param state the new state
         * @return this builder
         */
        public Builder willSetStateTo(String state) {
            scenarioConfig.put("newState", state);
            return this;
        }

        /**
         * Builds the {@link StubMapping}.
         *
         * @return the constructed stub mapping
         */
        public StubMapping build() {
            request.putIfAbsent("url", Map.of("type", "Any"));
            if (!scenarioConfig.isEmpty() && !scenarioConfig.containsKey("name")) {
                throw new IllegalArgumentException("Scenario states require inScenario(name)");
            }
            if (!requestHeaders.isEmpty()) {
                request.put("headers", new LinkedHashMap<>(requestHeaders));
            }
            if (!requestQueryParams.isEmpty()) {
                request.put("queryParams", new LinkedHashMap<>(requestQueryParams));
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
