/**
 * Pattern matcher for request matching.
 */
export interface StringMatcher {
  equalTo?: string;
  matches?: string;
  contains?: string;
  equalToJson?: string;
  matchesJsonPath?: string;
}

/**
 * Request pattern definition for a stub.
 */
export interface RequestPattern {
  method?: string;
  urlPath?: string;
  urlPathPattern?: string;
  urlPattern?: string;
  headers?: Record<string, StringMatcher>;
  queryParameters?: Record<string, StringMatcher>;
  bodyPatterns?: StringMatcher[];
}

/**
 * Response definition for a stub.
 */
export interface ResponseDefinition {
  status?: number;
  body?: string;
  bodyFileName?: string;
  headers?: Record<string, string>;
  fixedDelayMilliseconds?: number;
  fault?: string;
}

/**
 * Full stub mapping definition.
 */
export interface StubMapping {
  name?: string;
  priority?: number;
  request: RequestPattern;
  response: ResponseDefinition;
  scenarioName?: string;
  requiredScenarioState?: string;
  newScenarioState?: string;
}

/**
 * Response from creating a stub.
 */
export interface StubCreatedResponse {
  id: string;
  [key: string]: unknown;
}

/**
 * Health check response.
 */
export interface HealthResponse {
  status: string;
  [key: string]: unknown;
}

/**
 * Version response.
 */
export interface VersionResponse {
  version: string;
  [key: string]: unknown;
}

/**
 * Journal entry representing a recorded request.
 */
export interface JournalEntry {
  id: string;
  request: {
    method: string;
    url: string;
    headers?: Record<string, string>;
    body?: string;
  };
  response: {
    status: number;
    headers?: Record<string, string>;
    body?: string;
  };
  timestamp: string;
  [key: string]: unknown;
}

/**
 * Options for creating a MockPilot container.
 */
export interface MockPilotContainerOptions {
  /** Docker image tag (default: "latest") */
  tag?: string;
  /** Full image name override (default: "mockpilot/mockpilot") */
  image?: string;
  /** Startup timeout in milliseconds (default: 30000) */
  startupTimeoutMs?: number;
}
