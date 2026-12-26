package org.mockpilot.testcontainers;

import org.testcontainers.containers.GenericContainer;
import org.testcontainers.containers.wait.strategy.Wait;
import org.testcontainers.utility.DockerImageName;

import java.time.Duration;

/**
 * Testcontainers module for MockPilot API mock server.
 *
 * <p>Starts a MockPilot container exposing two ports: one for mock traffic (default 8080)
 * and one for the admin API (default 8081). The container is considered ready when the
 * admin health endpoint responds with HTTP 200.</p>
 *
 * <pre>{@code
 * try (MockPilotContainer container = new MockPilotContainer()) {
 *     container.start();
 *     MockPilotClient client = container.getClient();
 *     client.stubFor(StubMapping.builder()
 *         .method("GET")
 *         .urlPath("/api/hello")
 *         .status(200)
 *         .body("{\"message\": \"hello\"}")
 *         .build());
 * }
 * }</pre>
 */
public class MockPilotContainer extends GenericContainer<MockPilotContainer> {

    public static final String DEFAULT_IMAGE = "mockpilot/mockpilot";
    public static final String DEFAULT_TAG = "latest";
    public static final int MOCK_PORT = 8080;
    public static final int ADMIN_PORT = 8081;

    private MockPilotClient client;

    /**
     * Creates a MockPilotContainer with the default image {@code mockpilot/mockpilot:latest}.
     */
    public MockPilotContainer() {
        this(DockerImageName.parse(DEFAULT_IMAGE + ":" + DEFAULT_TAG));
    }

    /**
     * Creates a MockPilotContainer with the specified image tag.
     *
     * @param tag the Docker image tag (e.g. "0.1.0")
     */
    public MockPilotContainer(String tag) {
        this(DockerImageName.parse(DEFAULT_IMAGE + ":" + tag));
    }

    /**
     * Creates a MockPilotContainer with a fully qualified Docker image name.
     *
     * @param dockerImageName the Docker image name
     */
    public MockPilotContainer(DockerImageName dockerImageName) {
        super(dockerImageName);
        withExposedPorts(MOCK_PORT, ADMIN_PORT);
        withEnv("MOCKPILOT_ADMIN_BIND", "0.0.0.0");
        waitingFor(Wait.forHttp("/health")
                .forPort(ADMIN_PORT)
                .forStatusCode(200)
                .withStartupTimeout(Duration.ofSeconds(30)));
    }

    /**
     * Returns the URL for mock traffic (the port your application under test should call).
     *
     * @return the mock base URL, e.g. {@code http://localhost:32789}
     */
    public String getMockUrl() {
        return String.format("http://%s:%d", getHost(), getMappedPort(MOCK_PORT));
    }

    /**
     * Returns the URL for the admin API.
     *
     * @return the admin base URL, e.g. {@code http://localhost:32790}
     */
    public String getAdminUrl() {
        return String.format("http://%s:%d", getHost(), getMappedPort(ADMIN_PORT));
    }

    /**
     * Returns a pre-configured {@link MockPilotClient} pointing at this container's admin API.
     * The client is created lazily and reused.
     *
     * @return the admin client
     */
    public MockPilotClient getClient() {
        if (client == null) {
            client = new MockPilotClient(getAdminUrl());
        }
        return client;
    }

    /**
     * Shorthand to register a stub mapping via the admin API.
     *
     * @param stub the stub mapping to register
     * @return the stub ID assigned by MockPilot
     * @throws MockPilotClientException if the request fails
     */
    public String stubFor(StubMapping stub) {
        return getClient().stubFor(stub);
    }

    /**
     * Import an OpenAPI specification to auto-generate stubs.
     *
     * @param openApiSpec the OpenAPI spec as a JSON or YAML string
     * @throws MockPilotClientException if the request fails
     */
    public void importOpenApi(String openApiSpec) {
        getClient().importOpenApi(openApiSpec);
    }

    /**
     * Reset all stubs, journal entries, and scenarios.
     *
     * @throws MockPilotClientException if the request fails
     */
    public void reset() {
        getClient().reset();
    }

    /**
     * Configures the MockPilot mock port. Must be called before {@link #start()}.
     *
     * @param port the internal mock port
     * @return this container for fluent chaining
     */
    public MockPilotContainer withMockPort(int port) {
        withEnv("MOCKPILOT_PORT", String.valueOf(port));
        return this;
    }

    /**
     * Configures the MockPilot admin port. Must be called before {@link #start()}.
     *
     * @param port the internal admin port
     * @return this container for fluent chaining
     */
    public MockPilotContainer withAdminPort(int port) {
        withEnv("MOCKPILOT_ADMIN_PORT", String.valueOf(port));
        return this;
    }
}
