import test from 'node:test'
import assert from 'node:assert/strict'
import { build } from 'esbuild'

const bundle = await build({
  stdin: { contents: "export * from './src/monitor/model'; export * from './src/monitor/snapshot'", resolveDir: process.cwd() },
  bundle: true, format: 'esm', write: false, define: { 'import.meta.env.DEV': 'false' },
})
const { readSnapshot, cap, isCallback, isError, metrics, buckets, statusGroups, redact, inRange } =
  await import('data:text/javascript;base64,' + Buffer.from(bundle.outputFiles[0].text).toString('base64'))

function mockSummary(t, rows) {
  const calls = []
  t.mock.method(globalThis, 'fetch', async url => {
    const { pathname, searchParams } = new URL(url, 'http://localhost')
    assert.equal(pathname, '/journal/summary')
    const offset = Number(searchParams.get('offset'))
    const limit = Number(searchParams.get('limit'))
    assert.ok(limit > 0 && limit <= 1000)
    calls.push({ limit, offset })
    return Response.json({ events: rows.slice(offset, offset + limit), total: rows.length })
  })
  return calls
}

test('a rolling journal resyncs on ID changes and forgets cleared rows', async t => {
  const rows = Array.from({ length: 1100 }, (_, id) => ({ id }))
  const calls = mockSummary(t, rows)
  const first = await readSnapshot()
  assert.deepEqual(first.events, rows)
  assert.equal(calls.length, 2)
  assert.equal(await readSnapshot(first), first)
  assert.equal(calls[2].limit, 50)
  rows.pop()
  rows.unshift({ id: 'new' })
  const next = await readSnapshot(first)
  assert.deepEqual(next.events, rows)
  assert.equal(calls.length, 4)
  rows.splice(0, 70, ...Array.from({ length: 70 }, (_, i) => ({ id: 'batch' + i })))
  assert.deepEqual((await readSnapshot(next)).events, rows)
  rows.length = 0
  assert.deepEqual(await readSnapshot(next), { events: [], total: 0 })
})

test('the bounded snapshot deduplicates overlaps without hiding the retained count', async t => {
  const rows = Array.from({ length: cap + 321 }, (_, id) => ({ id }))
  rows[1000] = rows[999]
  mockSummary(t, rows)
  const result = await readSnapshot()
  assert.equal(result.total, rows.length)
  assert.equal(result.events.length, cap - 1)
  assert.equal(new Set(result.events.map(e => e.id)).size, result.events.length)
})

test('callback classification uses a complete path segment or explicit metadata', () => {
  const check = (url, tag, method = 'POST') => isCallback({ request: { url, method } }, { metadata: { callback: tag } })
  assert.equal(check('/v2/webhooks/paid'), true)
  assert.equal(check('/callback?event=paid'), true)
  assert.equal(check('/mywebhook?next=/callback'), false)
  assert.equal(check('/events', true), true)
  assert.equal(check('/callbacks', true, 'WEBSOCKET'), false)
})

test('legacy misses, fallback errors, custom statuses and zero latency are counted correctly', () => {
  const rows = [
    { wasMatched: false, response: null, durationMs: null },
    { wasMatched: true, response: { status: 200 }, matchResult: { explanation: 'Response error' }, durationMs: 0 },
    { wasMatched: true, response: { status: 699 }, durationMs: 10 },
    { wasMatched: true, response: { status: 101 }, durationMs: 5 },
  ]
  assert.deepEqual(rows.map(isError), [true, true, true, false])
  assert.equal(metrics(rows).mean, 5)
  assert.equal(metrics([]).mean, null)
  assert.equal(metrics([]).matchRate, null)
  assert.equal(statusGroups(rows).reduce((n, group) => n + group.count, 0), rows.length)
})

test('rolling periods include exact boundaries and place the newest event in the last bucket', () => {
  const rows = [0, 1_800_000, 3_600_000, 3_600_001].map(ms => ({ timestamp: new Date(4_000_000 - ms).toISOString() }))
  const sample = inRange(rows, '1h', 4_000_000)
  assert.equal(sample.length, 3)
  assert.deepEqual(buckets(sample, 400_000, 4_000_000, 2).map(b => b.total), [1, 2])
})

test('credential masking traverses nested arrays without altering the original payload', () => {
  const source = { Authorization: 'private', fields: [{ 'X-API-Key': 'private', access_token: 'private', count: 3 }] }
  const safe = redact(source)
  assert.ok(!JSON.stringify(safe).includes('private'))
  assert.equal(safe.fields[0].count, 3)
  assert.equal(source.Authorization, 'private')
})
