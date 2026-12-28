import { useEffect, useState } from 'react'
import { Link, useSearchParams } from 'react-router-dom'
import { ArrowUpRight, ChevronRight } from 'lucide-react'
import { listProtocolStubs, protocols, type Protocol, type ProtocolStub } from '../../api/client'
import { useMonitor } from '../../monitor/Monitor'
import { pathOf, redact } from '../../monitor/model'
import { Dialog, Pagination } from '../common'

export function ProtocolPicker() {
  const [params, setParams] = useSearchParams()
  return <select aria-label="Stub protocol" className="field" value={params.get('protocol') || 'http'}
    onChange={e => setParams(e.target.value === 'http' ? {} : { protocol: e.target.value })}>
    <option value="http">HTTP</option>
    {Object.entries(protocols).map(([id, title]) => <option key={id} value={id}>{title}</option>)}
  </select>
}

function target(s: ProtocolStub) {
  if (s.service) return `/${s.service}/${s.method}`
  if (s.urlPattern) return pathOf(s.urlPattern)
  return [s.operationType || 'Any operation', s.operationName?.value].join(' ')
}

export default function ProtocolStubs({ protocol }: { protocol: Protocol }) {
  const [params, setParams] = useSearchParams()
  const [rows, setRows] = useState<ProtocolStub[]>()
  const [failed, setFailed] = useState(false)
  const [query, setQuery] = useState('')
  const [page, setPage] = useState(1)
  const { updated, refresh } = useMonitor()
  useEffect(() => {
    let cancelled = false
    listProtocolStubs(protocol).then(result => {
      if (!cancelled) { setRows(result.stubs); setFailed(false) }
    }).catch(() => { if (!cancelled) setFailed(true) })
    return () => { cancelled = true }
  }, [protocol, updated])
  const id = params.get('stub')
  const selected = rows?.find(s => s.id === id)
  const filtered = rows?.filter(s => [s.id, s.name, target(s)].join(' ').toLowerCase().includes(query.trim().toLowerCase())) || []
  const current = Math.max(1, Math.min(page, Math.ceil(filtered.length / 25)))
  const name = protocols[protocol]
  return <div className="page">
    <header className="page-heading">
      <div><h1>Stubs</h1><p>{rows ? rows.length : '—'} registered {name} stubs · Read only</p></div>
      <ProtocolPicker />
    </header>
    <section className="panel overflow-hidden">
      <div className="p-4">
        <input type="search" className="field w-full" aria-label={`Search ${name} stubs`} placeholder="Search by name, pattern or ID"
          value={query} onChange={e => { setQuery(e.target.value); setPage(1) }} />
      </div>
      {failed ? <p className="empty" role="alert">Could not load {name} stubs. <button className="btn" onClick={() => void refresh()}>Retry</button></p>
        : !rows ? <p className="empty">Loading…</p> : !filtered.length ?
          <p className="empty">{query ? 'No stubs match your search.' : `No ${name} stubs registered.`}</p> : <>
          <table className="data-table">
            <thead><tr><th>Pattern</th><th>Name</th><th aria-label="Inspect" /></tr></thead>
            <tbody>{filtered.slice((current - 1) * 25, current * 25).map(stub =>
              <tr key={stub.id} onClick={() => setParams({ protocol, stub: stub.id })} className="cursor-pointer hover:bg-gray-50">
                <td><button className="font-mono max-w-[38vw] truncate">{target(stub)}</button></td>
                <td><div className="max-w-[30vw] truncate">{stub.name || stub.id.slice(0, 8)}</div></td>
                <td className="w-10"><ChevronRight size={16} /></td>
              </tr>)}</tbody>
          </table>
          <Pagination total={filtered.length} pageSize={25} page={current} onPage={setPage} />
        </>}
    </section>
    {id && rows && <Dialog title={name + ' stub'} drawer onClose={() => setParams({ protocol }, { replace: true })}>
      {selected ? <div className="space-y-4">
        <h3 className="break-all">{selected.name || target(selected)}</h3>
        {protocol === 'websocket' && <Link className="text-link" to={`/journal?stub=${selected.id}&method=WEBSOCKET`}>
          View recorded exchanges <ArrowUpRight size={14} /></Link>}
        <p className="muted">Current matching rules and response configuration</p>
        <pre className="details-box whitespace-pre-wrap break-all">{JSON.stringify(redact(selected), null, 2)}</pre>
      </div> : 'This stub is no longer registered.'}
    </Dialog>}
  </div>
}
