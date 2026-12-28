import test from 'node:test'
import assert from 'node:assert/strict'
import { build } from 'esbuild'

const bundle = await build({
  entryPoints: ['src/components/reports/report.ts'], bundle: true, format: 'esm',
  write: false, define: { 'import.meta.env.DEV': 'false' },
})
const { buildReport, csvCell, reportCsv, downloadReport } = await import(
  'data:text/javascript;base64,' + Buffer.from(bundle.outputFiles[0].text).toString('base64')
)

const updated = Date.parse('2026-12-27T06:00:00Z')
const stubId = '11111111-1234-4111-8111-111111111111'
const byId = new Map([[stubId, { name: 'private-name', metadata: { callback: true } }]])
function event(url, status, durationMs, extras = {}) {
  return {
    timestamp: new Date(updated - 1000).toISOString(), durationMs, wasMatched: true,
    request: { method: 'POST', url, headers: { Authorization: 'private-header' }, body: 'private-body' },
    response: status ? { status, body: 'private-response' } : null,
    ...extras,
  }
}
const events = [
  event('/orders?token=private-query', 200, 0, { stubId }),
  event('/orders?order=10', 503, 120, { stubId }),
  event('/orders', 200, 60, { request: { method: 'GET', url: '/orders' } }),
  event('/webhooks/paid', 404, null, { wasMatched: false }),
  event('/events', 200, 20, { wasMatched: false, matchResult: { explanation: 'Proxied to recording target' } }),
  event('/users/private@example.org', 200, 0, { matchResult: { explanation: 'Response error: private-explanation' } }),
  event('/old', 404, 300, { timestamp: new Date(updated - 3_600_001).toISOString() }),
]
const source = { events, total: 12432, updated, range: '1h', byId }

test('report aggregates by method and query-free path and prioritizes errors', () => {
  const { report, paths } = buildReport(source, 'all', '')
  assert.deepEqual(report.summary, {
    requests: 6, matched: 4, unmatched: 1, proxied: 1, errors: 3, callbacks: 3,
    matchRatePercent: 66.67, timed: 5, meanMs: 40, p95Ms: 120,
  })
  assert.equal(report.endpoints.length, 5)
  assert.equal(paths[0], '/orders')
  assert.equal(report.endpoints[0].method, 'POST')
  assert.equal(report.endpoints[0].matchedStub, stubId)
  assert.equal(report.endpoints[0].requests, 2)
  assert.equal(report.endpoints[0].meanMs, 60)
  assert.equal(report.endpoints[4].errors, 0)
  assert.equal(report.statusGroups.find(s => s.label.startsWith('2xx')).count, 4)
  assert.equal(report.scope.scanned, 7)
  assert.equal(report.scope.retained, 12432)
  assert.equal(report.scope.partial, true)
  assert.equal(report.scope.start, '2026-12-27T05:00:00.000Z')
})

test('report filters combine and distinguish unmatched traffic from proxy traffic', () => {
  const run = (traffic, stub = '') => buildReport(source, traffic, stub).report
  assert.equal(run('callbacks').summary.requests, 3)
  assert.equal(run('callbacks', stubId).summary.requests, 2)
  assert.equal(run('unmatched').summary.requests, 1)
  assert.equal(run('unmatched').summary.p95Ms, null)
  assert.equal(run('errors').summary.requests, 3)
  assert.equal(run('errors', stubId).summary.requests, 1)
  assert.equal(run('all', 'missing').summary.matchRatePercent, null)
  const complete = buildReport({ ...source, range: 'all', total: events.length }, 'all', '').report
  assert.equal(complete.scope.partial, false)
  assert.equal(complete.summary.requests, 7)
})

test('export formats use local references and exclude identifiers in raw paths and payload fields', () => {
  const { report } = buildReport(source, 'all', '')
  const csv = reportCsv(report)
  for (const data of [JSON.stringify(report), csv]) {
    assert.doesNotMatch(data, /private|\/orders|webhooks|Authorization|example.org/)
    assert.match(data, /E001/)
    assert.match(data, /12432/)
  }
  assert.equal(csv.trimEnd().split('\r\n').length, 1 + report.endpoints.length)
  assert.equal(csvCell('hello, "there"'), '"hello, ""there"""')
  for (const formula of ['=SUM(A1)', ' +10', '\t-9', '\r\n@A1']) {
    assert.ok(csvCell(formula).startsWith('"\''))
  }
})

test('CSV and JSON downloads contain the same complete preview data', async t => {
  let href, filename, blob
  t.mock.method(URL, 'createObjectURL', value => { blob = value; return 'blob:report' })
  t.mock.method(URL, 'revokeObjectURL', value => { assert.equal(value, href) })
  globalThis.document = { createElement: () => ({ click() { href = this.href; filename = this.download } }) }
  globalThis.window = { setTimeout: callback => callback() }
  t.after(() => { delete globalThis.document; delete globalThis.window })
  const { report } = buildReport(source, 'errors', '')
  downloadReport(report, 'json')
  assert.ok(filename.endsWith('.json'))
  assert.deepEqual(JSON.parse(await blob.text()), report)
  downloadReport(report, 'csv')
  assert.ok(filename.endsWith('.csv'))
  assert.equal(await blob.text(), reportCsv(report))
})

test('including paths is opt-in and excludes query strings and authorities', () => {
  const data = { ...source, events: [event('https://private:secret@example.test/orders?token=hidden', 200, 4)] }
  const { report } = buildReport(data, 'all', '', true)
  assert.equal(report.endpoints[0].path, '/orders')
  assert.match(reportCsv(report), /\/orders/)
  assert.doesNotMatch(JSON.stringify(report), /secret|example\.test|hidden/)
})
