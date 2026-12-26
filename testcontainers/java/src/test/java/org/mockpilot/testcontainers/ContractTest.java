package org.mockpilot.testcontainers;

import com.fasterxml.jackson.databind.JsonNode;
import com.fasterxml.jackson.databind.ObjectMapper;
import com.sun.net.httpserver.HttpServer;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.Assumptions;
import java.net.InetSocketAddress;
import java.net.URI;
import java.net.http.HttpClient;
import java.net.http.HttpRequest;
import java.net.http.HttpResponse;
import java.nio.charset.StandardCharsets;
import java.nio.file.Path;
import java.time.Duration;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import static org.junit.jupiter.api.Assertions.*;

class ContractTest {
    private final ObjectMapper json = new ObjectMapper();
    private JsonNode fixture() throws Exception {
        return json.readTree(Path.of("..", "..", "fixtures", "admin-contract.json").toFile());
    }
    private StubMapping example() throws Exception {
        JsonNode source = fixture().get("createStub");
        return StubMapping.builder().name(source.get("name").asText())
            .method("GET").urlPath(source.at("/request/url/value").asText())
            .status(200).jsonBody(source.at("/response/body/value"))
            .withResponseHeader("Content-Type", "application/json").build();
    }

    @Test void sendsCanonicalWirePayloads() throws Exception {
        List<JsonNode> captured = new ArrayList<>();
        List<String> keys = new ArrayList<>();
        HttpServer server = HttpServer.create(new InetSocketAddress("127.0.0.1", 0), 0);
        server.createContext("/", exchange -> {
            captured.add(json.readTree(exchange.getRequestBody()));
            keys.add(exchange.getRequestHeaders().getFirst("X-API-Key"));
            byte[] reply = "{\"id\":\"example\"}".getBytes(StandardCharsets.UTF_8);
            exchange.getResponseHeaders().set("Content-Type", "application/json");
            exchange.sendResponseHeaders(201, reply.length);
            exchange.getResponseBody().write(reply);
            exchange.close();
        });
        server.start();
        try {
            MockPilotClient client = new MockPilotClient("http://127.0.0.1:" + server.getAddress().getPort(), "test-key");
            client.stubFor(example());
            ((com.fasterxml.jackson.databind.node.ObjectNode)captured.get(0)).remove("id");
            assertEquals(fixture().get("createStub"), captured.get(0));
            StubMapping stateful = StubMapping.builder().method("POST").urlPath("/legacy")
                .withRequestHeader("X-Test", "yes").withQueryParam("q", "contains", "value")
                .withRequestBodyEqualToJson("{\"ok\":true}")
                .status(201).body("created").withResponseHeader("X-Test", "yes").withFixedDelay(5)
                .inScenario("flow").whenScenarioStateIs("Started").willSetStateTo("Done").build();
            client.batchCreateStubs(List.of(stateful));
            JsonNode stub = captured.get(1).at("/stubs/0");
            assertEquals("UrlPath", stub.at("/request/url/type").asText());
            assertTrue(stub.at("/request/bodyPatterns/0/value/json/ok").asBoolean());
            assertEquals("Contains", stub.at("/request/queryParams/q/type").asText());
            assertEquals("Literal", stub.at("/response/body/type").asText());
            assertEquals("yes", stub.at("/response/headers/X-Test/0").asText());
            assertEquals(5, stub.at("/response/delay/milliseconds").asInt());
            assertEquals("flow", stub.at("/scenario/name").asText());
            client.batchDeleteStubs(List.of("example"));
            assertEquals("example", captured.get(2).at("/ids/0").asText());
            for (String spec : List.of(fixture().at("/openApiImport/spec").asText(), "openapi: '3.0.0'")) {
                client.importOpenApi(spec);
                assertEquals(spec, captured.get(captured.size()-1).get("spec").asText());
            }
            assertTrue(keys.stream().allMatch("test-key"::equals));
        } finally { server.stop(0); }
    }

    @Test void preservesExplicitPrioritiesIncludingZeroAndNegative() {
        assertFalse(StubMapping.builder().build().toRequestBody().containsKey("priority"));
        for (int value : new int[]{0, -1, 5}) {
            assertEquals(value, StubMapping.builder().priority(value).build().toRequestBody().get("priority"));
        }
    }

    @Test void serviceConformance() throws Exception {
        String admin = System.getenv("MOCKPILOT_ADMIN_URL"), mock = System.getenv("MOCKPILOT_MOCK_URL");
        Assumptions.assumeTrue(admin != null && mock != null, "Set disposable server URLs to run conformance");
        MockPilotClient client = new MockPilotClient(admin, System.getenv("MOCKPILOT_API_KEY"));
        HttpClient http = HttpClient.newBuilder().connectTimeout(Duration.ofSeconds(5)).build();
        client.reset();
        try {
            String id = client.stubFor(example());
            HttpResponse<String> response = get(http, mock, "/api/hello");
            assertEquals(200, response.statusCode());
            assertEquals("hello", json.readTree(response.body()).get("message").asText());
            assertEquals(id, json.readTree(client.getStub(id)).get("id").asText());
            JsonNode batch = json.readTree(client.batchCreateStubs(List.of(
                StubMapping.builder().method("GET").urlPath("/first").status(200).body("first").build(),
                StubMapping.builder().method("GET").urlPath("/second").status(201).body("second").build())));
            assertEquals(2, batch.get("stubs").size());
            assertEquals(201, get(http, mock, "/second").statusCode());
            client.batchDeleteStubs(List.of(batch.at("/stubs/0/id").asText(), batch.at("/stubs/1/id").asText()));
            assertEquals(404, get(http, mock, "/second").statusCode());
            client.importOpenApi(fixture().at("/openApiImport/spec").asText());
            assertEquals(200, get(http, mock, "/imported").statusCode());
            assertTrue(json.readTree(client.getJournalCount()).get("count").asInt() >= 4);
            client.deleteStub(id);
            assertEquals(404, get(http, mock, "/api/hello").statusCode());
        } finally { client.reset(); }
    }
    private HttpResponse<String> get(HttpClient client, String base, String path) throws Exception {
        return client.send(HttpRequest.newBuilder(URI.create(base.replaceAll("/$", "") + path))
            .timeout(Duration.ofSeconds(5)).GET().build(), HttpResponse.BodyHandlers.ofString());
    }
}
