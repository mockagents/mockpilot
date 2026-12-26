import type { StubMapping, ServeEvent, Scenario, VersionInfo, RecordingState } from './types'

const BASE_URL = '/api'

async function fetchJson<T>(path: string, options?: RequestInit): Promise<T> {
  const res = await fetch(`${BASE_URL}${path}`, {
    headers: { 'Content-Type': 'application/json' },
    ...options,
  })
  if (!res.ok) {
    const text = await res.text()
    throw new Error(`${res.status}: ${text}`)
  }
  if (res.status === 204) return {} as T
  // Some endpoints (e.g. POST /reset) return 200 with an empty body.
  const text = await res.text()
  return (text ? JSON.parse(text) : {}) as T
}

// === Stubs ===

export async function listStubs(): Promise<{ stubs: StubMapping[]; total: number }> {
  return fetchJson('/stubs')
}

export async function getStub(id: string): Promise<StubMapping> {
  return fetchJson(`/stubs/${id}`)
}

export async function createStub(stub: Partial<StubMapping>): Promise<StubMapping> {
  return fetchJson('/stubs', { method: 'POST', body: JSON.stringify(stub) })
}

export async function updateStub(id: string, stub: Partial<StubMapping>): Promise<StubMapping> {
  return fetchJson(`/stubs/${id}`, { method: 'PUT', body: JSON.stringify(stub) })
}

export async function deleteStub(id: string): Promise<void> {
  return fetchJson(`/stubs/${id}`, { method: 'DELETE' })
}

export async function batchDeleteStubs(ids: string[]): Promise<{ deleted: number }> {
  return fetchJson('/stubs/batch/delete', { method: 'POST', body: JSON.stringify({ ids }) })
}

// === Journal ===

export async function getJournal(limit = 50, offset = 0): Promise<{ events: ServeEvent[]; total: number }> {
  return fetchJson(`/journal?limit=${limit}&offset=${offset}`)
}

export async function getJournalEvent(id: string): Promise<ServeEvent> {
  return fetchJson(`/journal/${id}`)
}

export async function clearJournal(): Promise<void> {
  return fetchJson('/journal', { method: 'DELETE' })
}

export async function getJournalCount(): Promise<{ count: number }> {
  return fetchJson('/journal/count')
}

// === Scenarios ===

export async function listScenarios(): Promise<{ scenarios: Scenario[] }> {
  return fetchJson('/scenarios')
}

export async function resetAllScenarios(): Promise<void> {
  return fetchJson('/scenarios/reset', { method: 'POST' })
}

export async function resetScenario(name: string): Promise<void> {
  return fetchJson(`/scenarios/${encodeURIComponent(name)}/reset`, { method: 'POST' })
}

// === OpenAPI ===

export async function importOpenApi(spec: string): Promise<{ stubsCreated: number; stubs: StubMapping[] }> {
  return fetchJson('/openapi/import', { method: 'POST', body: JSON.stringify({ spec }) })
}

// === Recording ===

export async function startRecording(targetUrl: string, urlFilters: string[] = []): Promise<RecordingState> {
  return fetchJson('/recording/start', {
    method: 'POST',
    body: JSON.stringify({ targetUrl, urlFilters, sensitiveHeaders: ['Authorization', 'X-API-Key'] }),
  })
}

export async function stopRecording(): Promise<{ stubsGenerated: number }> {
  return fetchJson('/recording/stop', { method: 'POST' })
}

export async function getRecordingStatus(): Promise<RecordingState> {
  return fetchJson('/recording/status')
}

// === System ===

export async function getVersion(): Promise<VersionInfo> {
  return fetchJson('/version')
}

export async function getHealth(): Promise<{ status: string }> {
  return fetchJson('/health')
}

export async function resetAll(): Promise<void> {
  // /reset requires explicit confirmation (MP-009).
  return fetchJson('/reset?confirm=true', { method: 'POST' })
}
