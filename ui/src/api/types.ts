// TypeScript types matching Rust models

export interface StubMapping {
  id: string
  name?: string
  priority: number
  request: RequestPattern
  response: ResponseDefinition
  scenario?: ScenarioRef
  metadata: Record<string, unknown>
  persistent: boolean
  insertionIndex: number
  hitCount: number
  lastHitAt?: string
  createdAt: string
  updatedAt: string
}

export interface RequestPattern {
  method?: string | null
  url: UrlPattern
  headers: Record<string, StringPattern>
  query_params: Record<string, StringPattern>
  cookies: Record<string, StringPattern>
  body_patterns: StringPattern[]
  path_params: Record<string, StringPattern>
}

export type UrlPattern =
  | { type: 'Url'; value: string }
  | { type: 'UrlPath'; value: string }
  | { type: 'UrlRegex'; value: string }
  | { type: 'UrlPathRegex'; value: string }
  | { type: 'UrlPathTemplate'; value: string }
  | { type: 'Any' }

export type StringPattern =
  | { type: 'EqualTo'; value: string }
  | { type: 'Contains'; value: string }
  | { type: 'Matches'; value: string }
  | { type: 'EqualToJson'; value: { json: unknown; ignore_extra_elements: boolean; ignore_array_order: boolean } }
  | { type: 'MatchesJsonPath'; value: string }
  | { type: 'Absent' }
  | { type: 'Present' }

export interface ResponseDefinition {
  status: number
  statusMessage?: string
  headers: Record<string, string[]>
  body?: ResponseBody
  delay?: DelaySpec
  fault?: string
  transformers: string[]
  proxyBaseUrl?: string
}

export type ResponseBody =
  | { type: 'Literal'; value: string }
  | { type: 'Json'; value: unknown }
  | { type: 'Template'; value: string }
  | { type: 'Base64'; value: string }
  | { type: 'File'; value: string }

export type DelaySpec =
  | { type: 'Fixed'; milliseconds: number }
  | { type: 'Uniform'; lower: number; upper: number }

export interface ScenarioRef {
  name: string
  requiredState?: string
  newState?: string
}

export interface ServeEvent {
  id: string
  stubId?: string | null
  request: RecordedRequest
  response?: RecordedResponse | null
  wasMatched: boolean
  matchResult?: MatchResult
  timestamp: string
  durationMs?: number | null
}

export interface RecordedRequest {
  method: string
  url: string
  headers: Record<string, string>
  queryParams: Record<string, string>
  body?: string
}

export interface RecordedResponse {
  status: number
  headers: Record<string, string>
  body?: string
}

export interface MatchResult {
  distance: number
  is_exact: boolean
  explanation?: string | null
  sub_results: WeightedMatchResult[]
}

export interface WeightedMatchResult {
  result: MatchResult
  weight: number
  field_name: string
}

export interface Scenario {
  name: string
  namespace?: string
  currentState: string
  timeout?: { durationSeconds: number; targetState: string }
  createdAt: string
}

export interface VersionInfo {
  version: string
  name: string
}

export interface RecordingState {
  active: boolean
  targetUrl: string
  startedAt?: string
  interactionsCaptured: number
  urlFilters: string[]
}

export interface StubMatchDetail {
  stubId: string
  stubName?: string | null
  distance: number
  matchResult: MatchResult
}
