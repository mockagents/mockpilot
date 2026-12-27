import type { ServeEvent, StubMapping } from '../../api/types'
import { inRange, isCallback, isError, isMiss, metrics, pathOf, statusGroups, windowStart, type Range } from '../../monitor/model'
import { cap } from '../../monitor/snapshot'

export const trafficFilters = {
  all: 'All requests',
  errors: 'Errors',
  unmatched: 'Unmatched',
  callbacks: 'Callbacks',
}
export type Traffic = keyof typeof trafficFilters

interface Source {
  events: ServeEvent[]
  total: number
  updated: number
  range: Range
  byId: Map<string, StubMapping>
}

function aggregate(events: ServeEvent[], callback: (e: ServeEvent) => boolean) {
  const { total, matched, unmatched, errors, proxied, timed, mean, p95, matchRate } = metrics(events)
  const round = (n: number | null) => n === null ? null : Math.round(n * 100) / 100
  return {
    requests: total, matched, unmatched, proxied, errors, callbacks: events.filter(callback).length,
    matchRatePercent: round(matchRate), timed, meanMs: round(mean), p95Ms: p95,
  }
}

export function buildReport({ events, total, updated, range, byId }: Source, traffic: Traffic, stubId: string, includePaths = false) {
  const callback = (e: ServeEvent) => isCallback(e, e.stubId ? byId.get(e.stubId) : undefined)
  const include = { all: () => true, errors: isError, unmatched: isMiss, callbacks: callback }[traffic]
  const selected = inRange(events, range, updated).filter(e => (!stubId || e.stubId === stubId) && include(e))
  const groups = new Map<string, ServeEvent[]>()
  for (const event of selected) {
    const key = event.request.method + ' ' + pathOf(event.request.url)
    const group = groups.get(key)
    if (group) group.push(event)
    else groups.set(key, [event])
  }

  // Paths can contain names, account IDs and credentials even after stripping
  // the query string. Include them in downloads only on explicit opt-in.
  const rows = Array.from(groups.values(), group => {
    const { method, url } = group[0].request
    const stubId = group[0].stubId
    const matchedStub = stubId && group.every(e => e.stubId === stubId) ? stubId : null
    return { method, path: pathOf(url), matchedStub, counts: aggregate(group, callback) }
  }).sort((a, b) => b.counts.errors - a.counts.errors || b.counts.requests - a.counts.requests ||
    a.path.localeCompare(b.path) || a.method.localeCompare(b.method))

  const endpoints = rows.map(({ method, path, counts, matchedStub }, index) => ({
    endpoint: 'E' + String(index + 1).padStart(3, '0'),
    method: /^(GET|POST|PUT|DELETE|PATCH|HEAD|OPTIONS|TRACE|CONNECT|WEBSOCKET)$/.test(method) ? method : 'OTHER',
    ...(includePaths ? { path } : {}), matchedStub, ...counts,
  }))

  const start = range === 'all' ? events[events.length - 1]?.timestamp ?? null
    : new Date(windowStart(range, updated, events)).toISOString()
  const scope = {
    range, start, asOf: new Date(updated).toISOString(), traffic, stubId: stubId || null,
    retained: total, scanned: events.length, limit: cap, partial: events.length < total,
  }
  const statuses = statusGroups(selected)
  const report = {
    scope,
    summary: aggregate(selected, callback),
    statusGroups: statuses.map(({ label, count }) => ({ label, count })),
    endpoints,
  }
  return { report, statuses, paths: rows.map(row => row.path) }
}

type Report = ReturnType<typeof buildReport>['report']

// Quote fields according to CSV rules and neutralize spreadsheet expressions,
// including those preceded by whitespace and invisible control characters.
export function csvCell(value: string | number | boolean | null) {
  const text = String(value ?? '')
  const prefix = typeof value === 'string' && /^[\s\x00-\x1f]*[=+@-]/.test(text) ? "'" : ''
  return '"' + prefix + text.replace(/"/g, '""') + '"'
}

export function reportCsv({ scope, endpoints }: Report) {
  if (!endpoints.length) return ''
  const columns = Object.keys({ ...endpoints[0], ...scope })
  const rows = endpoints.map(row => Object.values({ ...row, ...scope }))
  return [columns, ...rows].map(row => row.map(csvCell).join(',')).join('\r\n') + '\r\n'
}

export function downloadReport(report: Report, format: 'csv' | 'json') {
  const csv = format === 'csv'
  const blob = new Blob([csv ? reportCsv(report) : JSON.stringify(report, null, 2)], {
    type: csv ? 'text/csv;charset=utf-8' : 'application/json;charset=utf-8',
  })
  const url = URL.createObjectURL(blob)
  const link = document.createElement('a')
  link.href = url
  link.download = `mockpilot-${report.scope.traffic}-${report.scope.asOf.replace(/[:.]/g, '-')}.${format}`
  link.click()
  window.setTimeout(() => URL.revokeObjectURL(url), 1000)
}
