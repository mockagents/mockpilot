import { normalizeStub } from "./wire";
import {
  GenericContainer,
  StartedTestContainer,
  Wait,
} from "testcontainers";
import {
  MockPilotContainerOptions,
  StubMapping,
  StubCreatedResponse,
  HealthResponse,
  VersionResponse,
} from "./types";

const DEFAULT_IMAGE = "mockpilot/mockpilot";
const DEFAULT_TAG = "latest";
const MOCK_PORT = 8080;
const ADMIN_PORT = 8081;

/**
 * Testcontainers module for MockPilot API mock server.
 *
 * @example
 * ```typescript
 * const container = await MockPilotContainer.start();
 * const client = container.client();
 *
 * await client.stubFor({
 *   request: { method: "GET", urlPath: "/api/hello" },
 *   response: { status: 200, body: '{"message": "hello"}' }
 * });
 *
 * // Use container.getMockUrl() in your tests
 * await container.stop();
 * ```
 */
export class MockPilotContainer {
  private container: StartedTestContainer;
  private _client: MockPilotClient | undefined;

  private constructor(container: StartedTestContainer) {
    this.container = container;
  }

  /**
   * Starts a new MockPilot container.
   *
   * @param options - optional container configuration
   * @returns a started MockPilot container
   */
  static async start(
    options?: MockPilotContainerOptions
  ): Promise<MockPilotContainer> {
    const image = options?.image ?? DEFAULT_IMAGE;
    const tag = options?.tag ?? DEFAULT_TAG;
    const startupTimeoutMs = options?.startupTimeoutMs ?? 30_000;

    const container = await new GenericContainer(`${image}:${tag}`)
      .withExposedPorts(MOCK_PORT, ADMIN_PORT)
      .withEnvironment({ MOCKPILOT_ADMIN_BIND: "0.0.0.0" })
      .withWaitStrategy(
        Wait.forHttp("/health", ADMIN_PORT).withStartupTimeout(startupTimeoutMs)
      )
      .start();

    return new MockPilotContainer(container);
  }

  /**
   * Returns the base URL for mock traffic.
   */
  getMockUrl(): string {
    return `http://${this.container.getHost()}:${this.container.getMappedPort(MOCK_PORT)}`;
  }

  /**
   * Returns the base URL for the admin API.
   */
  getAdminUrl(): string {
    return `http://${this.container.getHost()}:${this.container.getMappedPort(ADMIN_PORT)}`;
  }

  /**
   * Returns a lazily-created admin API client.
   */
  client(): MockPilotClient {
    if (!this._client) {
      this._client = new MockPilotClient(this.getAdminUrl());
    }
    return this._client;
  }

  /**
   * Shorthand for `client().stubFor(stub)`.
   */
  async stubFor(stub: StubMapping): Promise<string> {
    return this.client().stubFor(stub);
  }

  /**
   * Shorthand for `client().importOpenApi(spec)`.
   */
  async importOpenApi(spec: string): Promise<void> {
    return this.client().importOpenApi(spec);
  }

  /**
   * Shorthand for `client().reset()`.
   */
  async reset(): Promise<void> {
    return this.client().reset();
  }

  /**
   * Stops the container.
   */
  async stop(): Promise<void> {
    await this.container.stop();
  }

  /**
   * Returns the underlying Testcontainers StartedTestContainer.
   */
  getContainer(): StartedTestContainer {
    return this.container;
  }
}

/**
 * HTTP client for the MockPilot admin API.
 */
export class MockPilotClient {
  private baseUrl: string;

  constructor(adminUrl: string, private readonly apiKey?: string) {
    this.baseUrl = adminUrl.endsWith("/")
      ? adminUrl.slice(0, -1)
      : adminUrl;
  }

  // ---- Stubs ----

  /**
   * Registers a stub mapping. Returns the stub ID.
   */
  async stubFor(stub: StubMapping): Promise<string> {
    const res = await this.post<StubCreatedResponse>("/stubs", normalizeStub(stub));
    return res.id ?? JSON.stringify(res);
  }

  /** Retrieves all registered stubs. */
  async listStubs(): Promise<unknown> {
    return this.get("/stubs");
  }

  /** Retrieves a stub by ID. */
  async getStub(id: string): Promise<unknown> {
    return this.get(`/stubs/${id}`);
  }

  /** Deletes a stub by ID. */
  async deleteStub(id: string): Promise<void> {
    await this.doDelete(`/stubs/${id}`);
  }

  /** Creates multiple stubs in a batch. */
  async batchCreateStubs(stubs: StubMapping[]): Promise<unknown> {
    return this.post("/stubs/batch", { stubs: stubs.map(normalizeStub) });
  }

  /** Deletes multiple stubs by ID. */
  async batchDeleteStubs(ids: string[]): Promise<void> {
    await this.post("/stubs/batch/delete", { ids });
  }

  // ---- Journal ----

  /** Retrieves all journal entries. */
  async getJournal(): Promise<unknown> {
    return this.get("/journal");
  }

  /** Returns the journal entry count. */
  async getJournalCount(): Promise<unknown> {
    return this.get("/journal/count");
  }

  /** Retrieves a journal entry by ID. */
  async getJournalEntry(id: string): Promise<unknown> {
    return this.get(`/journal/${id}`);
  }

  /** Clears all journal entries. */
  async clearJournal(): Promise<void> {
    await this.doDelete("/journal");
  }

  // ---- Scenarios ----

  /** Lists all scenarios. */
  async getScenarios(): Promise<unknown> {
    return this.get("/scenarios");
  }

  /** Resets all scenarios. */
  async resetScenarios(): Promise<void> {
    await this.post("/scenarios/reset", {});
  }

  /** Resets a specific scenario. */
  async resetScenario(name: string): Promise<void> {
    await this.post(`/scenarios/${encodeURIComponent(name)}/reset`, {});
  }

  // ---- OpenAPI ----

  /** Imports an OpenAPI spec to auto-generate stubs. */
  async importOpenApi(spec: string): Promise<void> {
    await this.post("/openapi/import", { spec });
  }

  // ---- System ----

  /** Checks server health. */
  async health(): Promise<HealthResponse> {
    return this.get("/health") as Promise<HealthResponse>;
  }

  /** Returns server version. */
  async version(): Promise<VersionResponse> {
    return this.get("/version") as Promise<VersionResponse>;
  }

  /** Resets all stubs, journal, and scenarios. */
  async reset(): Promise<void> {
    // The server requires explicit confirmation on this destructive endpoint.
    await this.post("/reset?confirm=true", {});
  }

  // ---- Internal HTTP helpers ----

  private authHeaders(): Record<string, string> {
    return this.apiKey ? { "X-API-Key": this.apiKey } : {};
  }

  private async get(path: string): Promise<unknown> {
    const res = await fetch(`${this.baseUrl}${path}`, { headers: this.authHeaders() });
    if (!res.ok) {
      const body = await res.text();
      throw new Error(
        `MockPilot admin API returned ${res.status} for GET ${path}: ${body}`
      );
    }
    const text = await res.text();
    try {
      return JSON.parse(text);
    } catch {
      return text;
    }
  }

  private async post<T = unknown>(path: string, data: unknown): Promise<T> {
    const res = await fetch(`${this.baseUrl}${path}`, {
      method: "POST",
      headers: { ...this.authHeaders(), "Content-Type": "application/json" },
      body: JSON.stringify(data),
    });
    if (!res.ok) {
      const body = await res.text();
      throw new Error(
        `MockPilot admin API returned ${res.status} for POST ${path}: ${body}`
      );
    }
    const text = await res.text();
    try {
      return JSON.parse(text) as T;
    } catch {
      return text as unknown as T;
    }
  }

  private async postRaw(
    path: string,
    content: string,
    contentType: string
  ): Promise<void> {
    const res = await fetch(`${this.baseUrl}${path}`, {
      method: "POST",
      headers: { ...this.authHeaders(), "Content-Type": contentType },
      body: content,
    });
    if (!res.ok) {
      const body = await res.text();
      throw new Error(
        `MockPilot admin API returned ${res.status} for POST ${path}: ${body}`
      );
    }
  }

  private async doDelete(path: string): Promise<void> {
    const res = await fetch(`${this.baseUrl}${path}`, { method: "DELETE", headers: this.authHeaders() });
    if (!res.ok) {
      const body = await res.text();
      throw new Error(
        `MockPilot admin API returned ${res.status} for DELETE ${path}: ${body}`
      );
    }
  }
}
