import { useEffect, useState } from 'react'
import { Link } from 'react-router-dom'
import { ArrowUpRight, Check, Copy, Plus, X } from 'lucide-react'
import { toast } from 'sonner'
import { getJournalEvent, getNearMisses } from '../../api/client'
import type { MatchResult, ServeEvent, StubMatchDetail } from '../../api/types'
import { isCallback, isMiss, isProxy, number, outcome, pathOf, redact, responseIssue, stubLabel } from '../../monitor/model'
import { useMonitor } from '../../monitor/Monitor'
import { Dialog, Method, Status } from '../common'

function Payload({ title, value }: { title: string; value: unknown }) {
  let parsed = value
  if (typeof value === 'string') {
    try { parsed = JSON.parse(value) } catch { /* Plain text or binary representation. */ }
  }
  const text = typeof parsed === 'string' ? parsed : JSON.stringify(redact(parsed), null, 2)
  async function copy() {
    try { await navigator.clipboard.writeText(text); toast.success('Copied to clipboard') }
    catch { toast.error('Unable to copy. Select the text to copy it manually.') }
  }
  return <section className="payload">
    <div><h3>{title}</h3>
      {!!text && <button className="text-link" onClick={copy}><Copy size={13} /> Copy</button>}
    </div>
    {text ? <pre>{text}</pre> : <p className="muted">No body recorded</p>}
  </section>
}

function Scores({ match }: { match: MatchResult }) {
  return <div className="scores">
    {match.sub_results.map(({ result, weight, field_name }) =>
      <div key={field_name} className={result.is_exact ? 'exact' : 'miss'}>
        {result.is_exact ? <Check size={14} /> : <X size={14} />}
        <code>{field_name}</code>
        <span>{result.is_exact ? 'Match' : 'Mismatch'} · Weight {weight}</span>
      </div>)}
  </div>
}

function Diagnostics({ event }: { event: ServeEvent }) {
  const { byId } = useMonitor()
  const [near, setNear] = useState<StubMatchDetail[]>()
  const [failed, setFailed] = useState(false)
  const stub = event.request.method === 'WEBSOCKET' ? undefined : byId.get(event.stubId || '')
  const match = event.matchResult
  const compare = !event.wasMatched && event.request.method !== 'WEBSOCKET'
  useEffect(() => {
    if (!compare) return
    let cancelled = false
    getNearMisses(event.id)
      .then(res => { if (!cancelled) setNear(res.closestStubs) })
      .catch(() => { if (!cancelled) setFailed(true) })
    return () => { cancelled = true }
  }, [event.id, compare])
  const newStub = new URLSearchParams({
    new: isCallback(event) ? 'callback' : 'http',
    path: pathOf(event.request.url), method: event.request.method,
  })
  return <div className="space-y-5">
    <section className="details-box">
      <h3>Recorded match</h3>
      {match && <p className="muted">Distance {number(match.distance, 3)} · {match.is_exact ? 'Exact match' : 'No exact match'}</p>}
      {match && <Scores match={match} />}
      {!!stub && <Link to={`/stubs?stub=${stub.id}`} className="text-link mt-3">Inspect current stub <ArrowUpRight size={14} /></Link>}
      {compare && <Link to={`/stubs?${newStub}`} className="btn mt-3"><Plus size={15} /> Create stub from request</Link>}
    </section>
    {stub && <section>
      <h3>Current configuration</h3>
      <p className="muted mt-1">Priority {stub.priority} · HTTP {stub.response.status} · {stub.response.body?.type || 'No body'}</p>
      {stub.scenario && <p className="mt-2">Scenario {stub.scenario.name} requires {stub.scenario.requiredState || 'any state'}.</p>}
      {Date.parse(stub.updatedAt) > Date.parse(event.timestamp) && <p className="muted mt-2">The stub has changed since this request.</p>}
      {stub.response.delay && <Payload title="Delay" value={stub.response.delay} />}
    </section>}
    {compare && <section>
      <h3>Closest registered stubs</h3>
      <p className="muted my-2">Compared with current HTTP rules. A distance of 0 means the patterns match. Scenario state can still prevent a match.</p>
      {failed ? <p role="alert">Could not compare this request. It may have expired.</p> :
        !near ? <p>Comparing stubs…</p> : !near.length ? <p>No HTTP stubs are registered.</p> :
        near.map(detail => {
          const candidate = byId.get(detail.stubId)
          return <div key={detail.stubId} className="details-box mt-3">
            <Link className="text-link" to={`/stubs?stub=${detail.stubId}`}>
              {detail.stubName || (candidate && stubLabel(candidate)) || detail.stubId} <ArrowUpRight size={14} />
            </Link>
            <div className="muted mt-1">Distance {number(detail.distance, 3)}</div>
            {candidate && <div className="flex gap-2 items-start mt-2"><Method method={candidate.request.method || 'ANY'} />
              <code>{'value' in candidate.request.url ? pathOf(candidate.request.url.value) : '*'}</code></div>}
            <Scores match={detail.matchResult} />
          </div>
        })}
    </section>}
  </div>
}

function EventDetails({ event }: { event: ServeEvent }) {
  const [tab, setTab] = useState('Response')
  const { request, response, stubId, durationMs } = event
  const { byId } = useMonitor()
  const stub = request.method === 'WEBSOCKET' ? undefined : byId.get(stubId || '')
  const isWS = request.method === 'WEBSOCKET'
  const callback = isCallback(event, stub)
  const reason = responseIssue(event) ? event.matchResult?.explanation :
    isMiss(event) ? event.matchResult?.explanation === 'No stubs configured'
      ? 'No candidate stubs were found for this request.' : event.matchResult?.explanation || 'No matching stub was found.' :
    isProxy(event) ? 'The recording proxy handled this request.' :
    (response?.status ?? 0) >= 400 ? 'This request matched a stub that returned an error status.' : null

  return <div className="inspector">
    <div className="event-path"><Method method={request.method} /><code>{pathOf(request.url)}</code></div>
    <div className="event-summary">
      <Status status={response?.status} />
      <span>{outcome(event)}</span>
      {durationMs != null && <span>{number(durationMs)} ms</span>}
      <time dateTime={event.timestamp}>{new Date(event.timestamp).toLocaleString()}</time>
    </div>
    <div className="muted">Event ID <code>{event.id}</code></div>
    {stub && <Link className="text-link" to={`/stubs?stub=${stub.id}`}>{stubLabel(stub)} <ArrowUpRight size={14} /></Link>}
    {stubId && isWS && <Link className="text-link" to={`/stubs?protocol=websocket&stub=${stubId}`}>WebSocket stub <ArrowUpRight size={14} /></Link>}
    {!stub && stubId && !isWS && <p className="muted">Stub no longer registered · {stubId}</p>}
    {reason && <p className="details-box">{reason}</p>}
    <div className="tabs" role="group" aria-label="Request details">
      {['Response', 'Request', 'Diagnostics'].map(t => <button key={t} aria-pressed={t === tab} onClick={() => setTab(t)}>{t}</button>)}
    </div>
    {tab === 'Diagnostics' ? <Diagnostics event={event} /> : <>
      {tab === 'Request' ? <>
        <Payload title="Request body" value={request.body} />
        {!!Object.keys(request.queryParams).length && <Payload title="Query parameters" value={request.queryParams} />}
        <Payload title="Request headers" value={request.headers} />
      </> : response ? <>
        <Payload title={callback ? 'Callback response' : 'Response body'} value={response.body} />
        <Payload title="Response headers" value={response.headers} />
      </> : <p className="muted">This journal entry has no recorded response.</p>}
      <p className="muted">Common credential fields are masked. Review other values before sharing.</p>
    </>}
  </div>
}

export default function Inspector({ id, onClose }: { id: string; onClose: () => void }) {
  const [event, setEvent] = useState<ServeEvent>()
  const [failed, setFailed] = useState(false)
  useEffect(() => {
    let cancelled = false
    if (!/^[0-9a-f-]{36}$/i.test(id)) { setFailed(true); return }
    getJournalEvent(id).then(e => { if (!cancelled) setEvent(e) }).catch(() => { if (!cancelled) setFailed(true) })
    return () => { cancelled = true }
  }, [id])
  return <Dialog drawer title="Request details" onClose={onClose}>
    {event ? <EventDetails event={event} /> :
      failed ? <p role="alert">Unable to load this request. It may have expired or been cleared.</p> : 'Loading request…'}
  </Dialog>
}
