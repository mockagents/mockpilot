import { useState } from 'react'
import { Link, useSearchParams } from 'react-router-dom'
import { Plus, Search, Trash2, X } from 'lucide-react'
import { toast } from 'sonner'
import { clearJournal } from '../../api/client'
import { isCallback, isError, isMiss, isProxy, matchesQuery, number, responseIssue, statusCode, stubLabel } from '../../monitor/model'
import { useMonitor } from '../../monitor/Monitor'
import { Dialog, Pagination, RangePicker } from '../common'
import { RequestTable } from './RequestTable'

const titles = { journal: 'Request Journal', callbacks: 'Callbacks', errors: 'Errors' }
const pageSize = 25

export default function JournalView({ view }: { view: keyof typeof titles }) {
  const { filtered, byId, refresh, loading, error, total } = useMonitor()
  const [params, setParams] = useSearchParams()
  const [confirm, setConfirm] = useState(false)
  const [busy, setBusy] = useState(false)
  const q = params.get('q') || ''
  const stub = params.get('stub')
  const method = params.get('method')
  const status = params.get('status')
  const result = params.get('result')
  const slowest = params.get('sort') === 'slowest'
  const source = filtered.filter(e => {
    if (view === 'errors') return isError(e)
    if (view === 'callbacks') return isCallback(e, byId.get(e.stubId || ''))
    return true
  })
  const rows = source.filter(e =>
    (!stub || (e.stubId === stub && (method === 'WEBSOCKET' || e.request.method !== 'WEBSOCKET'))) &&
    (!method || method === e.request.method) &&
    (!status || statusCode(e) === Number(status)) &&
    (!q || matchesQuery(e, byId.get(e.stubId || ''), q)) &&
    (!result || (result === 'matched' && e.wasMatched) || (result === 'unmatched' && isMiss(e)) ||
      (result === 'proxy' && isProxy(e)) || (result === 'render' && responseIssue(e))))
  if (slowest) rows.sort((a, b) => (b.durationMs ?? -1) - (a.durationMs ?? -1))
  const page = Math.max(1, Math.min(Math.ceil(rows.length / pageSize), Math.floor(Number(params.get('page')) || 1)))
  const start = (page - 1) * pageSize
  const methods = new Set(source.map(e => e.request.method))
  if (method) methods.add(method)
  const codes = new Set([1, 2, 3, 4, 5, ...source.map(statusCode).filter(Boolean)])
  if (Number(status)) codes.add(Number(status))

  function change(name: string, value: string) {
    const next = new URLSearchParams(params)
    next.delete('page')
    if (value) next.set(name, value)
    else next.delete(name)
    setParams(next, { replace: true })
  }

  async function clear() {
    setBusy(true)
    try {
      await clearJournal()
      setConfirm(false)
      await refresh()
      toast.success('Journal cleared')
    } catch { toast.error('Could not clear the journal.') }
    finally { setBusy(false) }
  }

  return <div className="page">
    <header className="page-heading">
      <div><h1>{titles[view]}</h1>
        <p>{view === 'errors' ? 'Unmatched requests, response errors and HTTP 4xx or 5xx responses, including configured failures.'
          : view === 'callbacks' ? 'Incoming requests to callback or webhook paths and stubs marked as callbacks.'
          : 'Inspect recorded requests, responses and matching decisions.'}</p>
      </div>
      <div className="actions">
        <RangePicker />
        {view === 'journal' && <button disabled={!total} onClick={() => setConfirm(true)} className="btn"><Trash2 size={15} /> Clear journal</button>}
        {view === 'callbacks' && <Link className="btn primary" to="/stubs?new=callback"><Plus size={16} /> Callback stub</Link>}
      </div>
    </header>
    <section className="panel overflow-hidden" aria-label={titles[view]}>
      <div className="filters">
        <label className="search-field"><Search size={16} />
          <input type="search" value={q} aria-label="Search requests" placeholder="Path, stub, status or ID" onChange={e => change('q', e.target.value)} />
        </label>
        <select className="field" aria-label="Method" value={method || ''} onChange={e => change('method', e.target.value)}>
          <option value="">All methods</option>
          {[...methods].sort().map(m => <option key={m}>{m}</option>)}
        </select>
        <select className="field" aria-label="Status" value={status || ''} onChange={e => change('status', e.target.value)}>
          <option value="">All statuses</option>
          {[...codes].sort().map(code => <option value={code} key={code}>{code}xx</option>)}
          <option value="0">No status</option>
        </select>
        <select className="field" aria-label="Outcome" value={result || ''} onChange={e => change('result', e.target.value)}>
          <option value="">All outcomes</option>
          <option value="matched">Matched</option><option value="unmatched">Unmatched</option>
          <option value="render">Response error</option><option value="proxy">Proxied</option>
        </select>
        <select className="field" aria-label="Sort by" value={slowest ? 'slowest' : ''} onChange={e => change('sort', e.target.value)}>
          <option value="">Newest first</option><option value="slowest">Slowest first</option>
        </select>
      </div>
      <div className="filter-info">
        <span aria-live="polite">{number(rows.length)} of {number(source.length)} requests</span>
        {stub && <button className="text-link" onClick={() => change('stub', '')}>
          {byId.has(stub) ? stubLabel(byId.get(stub)!) : stub.slice(0, 8)} <X size={14} /></button>}
        {(stub || q || method || result || status || slowest) && <button className="text-link" onClick={() => setParams({})}>Clear filters</button>}
      </div>
      {rows.length ? <>
        <RequestTable events={rows.slice(start, start + pageSize)} />
        <Pagination total={rows.length} pageSize={pageSize} page={page} onPage={n => change('page', String(n))} />
      </> : <div className="empty">
        {loading ? 'Loading requests…' : error ? 'Journal unavailable.' : source.length ? 'No requests match your filters.'
          : view === 'errors' ? 'No errors recorded in this period.' : view === 'callbacks' ? 'No incoming callbacks recorded in this period.' : 'No requests in this period.'}
      </div>}
    </section>
    {confirm && <Dialog title="Clear the entire journal?" onClose={() => !busy && setConfirm(false)}>
      <p>This permanently deletes all {number(total)} retained entries, including entries outside these filters. Registered stubs will remain.</p>
      <div className="actions mt-5 justify-end">
        <button className="btn" disabled={busy} onClick={() => setConfirm(false)}>Cancel</button>
        <button className="btn danger" disabled={busy} onClick={clear}>Clear all entries</button>
      </div>
    </Dialog>}
  </div>
}
