import type { ServeEvent, StubMapping } from '../api/types'

export const ranges = { '1h': 'Last hour', '6h': 'Last 6 hours', '24h': 'Last 24 hours', '7d': 'Last 7 days', all: 'All retained' }
export type Range = keyof typeof ranges
const span = { '1h': 1, '6h': 6, '24h': 24, '7d': 168 }

export function windowStart(range: Range, now: number, events: ServeEvent[]) {
  return range === 'all'
    ? Math.min(now - 60_000, Date.parse(events[events.length - 1]?.timestamp) || now)
    : now - span[range] * 3_600_000
}

export function inRange(events: ServeEvent[], range: Range, now: number) {
  const start = windowStart(range, now, events)
  return range === 'all' ? events : events.filter(e => Date.parse(e.timestamp) >= start)
}

export function pathOf(url: string) {
  if (/^https?:\/\//i.test(url)) {
    try { return new URL(url).pathname } catch { return '' }
  }
  return url.split(/[?#]/, 1)[0]
}

export function isCallbackPath(url: string) {
  return /(?:^|\/)(?:callbacks?|webhooks?)(?:\/|$)/i.test(pathOf(url))
}

export function isCallback(e: ServeEvent, stub?: StubMapping) {
  if (e.request.method === 'WEBSOCKET') return false
  return stub?.metadata.callback === true || isCallbackPath(e.request.url)
}

export function isProxy(e: ServeEvent) {
  return !e.wasMatched && e.matchResult?.explanation === 'Proxied to recording target'
}

export function isMiss(e: ServeEvent) {
  return !e.wasMatched && !isProxy(e)
}

export function responseIssue(e: ServeEvent) {
  return !!e.matchResult?.explanation?.startsWith('Response error')
}

export function isError(e: ServeEvent) {
  return isMiss(e) || responseIssue(e) || (e.response?.status ?? 0) >= 400
}

export function outcome(e: ServeEvent) {
  if (responseIssue(e)) return 'Response error'
  if (isMiss(e)) return 'Unmatched'
  if (isProxy(e)) return 'Proxied'
  return 'Matched'
}

export function metrics(events: ServeEvent[]) {
  const times = events.flatMap(e => e.durationMs == null ? [] : [e.durationMs]).sort((a, b) => a - b)
  const total = events.length
  const matched = events.filter(e => e.wasMatched).length
  const errors = events.filter(isError).length
  const unmatched = events.filter(isMiss).length
  return {
    total, matched, unmatched, errors, proxied: total - matched - unmatched,
    matchRate: total ? matched / total * 100 : null,
    mean: times.length ? times.reduce((a, b) => a + b, 0) / times.length : null,
    p95: times[Math.ceil(times.length * .95) - 1] ?? null,
    timed: times.length,
  }
}

export function buckets(events: ServeEvent[], start: number, end: number, count: number) {
  const width = Math.max(1, (end - start) / count)
  const bins = Array.from({ length: count }, () => [] as ServeEvent[])
  for (const event of events) {
    const index = Math.floor((Date.parse(event.timestamp) - start) / width)
    bins[Math.max(0, Math.min(count - 1, index))].push(event)
  }
  return bins.map((bin, n) => ({ time: start + n * width, ...metrics(bin) }))
}

export function statusCode(e: ServeEvent) {
  return Math.floor((e.response?.status || 0) / 100)
}

export function statusGroups(events: ServeEvent[]) {
  const groups = [
    { label: '2xx Success', color: '#15b392', code: 2 },
    { label: '3xx Redirect', color: '#6086ef', code: 3 },
    { label: '4xx Client error', color: '#f6ac41', code: 4 },
    { label: '5xx Server error', color: '#ef6372', code: 5 },
    { label: '1xx Informational', color: '#9871df', code: 1 },
    { label: 'No status', color: '#abb5c8', code: 0 },
    ...[6, 7, 8, 9].map(code => ({ label: code + 'xx Other', color: '#a05383', code })),
  ]
  const counts = Array(10).fill(0)
  for (const event of events) counts[statusCode(event)]++
  return groups.map(group => ({
    ...group, count: counts[group.code] as number,
  })).filter(group => (group.code >= 2 && group.code <= 5) || group.count)
}

export function number(value: number | null, digits = 0) {
  return value == null ? '—' : value.toLocaleString('en-US', { maximumFractionDigits: digits })
}

export function timeLabel(value: string | number, seconds = false) {
  return new Date(value).toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit', second: seconds ? '2-digit' : undefined })
}

export function stubLabel(stub: StubMapping) {
  return stub.name || ('value' in stub.request.url ? pathOf(stub.request.url.value) : 'Any URL')
}

export function matchesQuery(e: ServeEvent, stub: StubMapping | undefined, text: string) {
  return [e.id, e.stubId, e.request.method, pathOf(e.request.url), e.response?.status, stub?.name, outcome(e)]
    .join(' ').toLowerCase().includes(text.trim().toLowerCase())
}

export const sensitive = /authorization|cookie|pass(word|wd)?$|secret|api[-_]?key|token|signature|session|credential|private[-_]?key/i

// Best-effort masking for structured data. Raw payloads are never used in reports.
export function redact(value: unknown): unknown {
  if (Array.isArray(value)) return value.map(redact)
  if (!value || typeof value !== 'object') return value
  return Object.fromEntries(Object.entries(value).map(([k, v]) => [k, sensitive.test(k) ? '••••••' : redact(v)]))
}
