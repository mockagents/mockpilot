import { useState } from 'react'
import { Link, useSearchParams } from 'react-router-dom'
import { ChevronRight, FileJson, Plus, Search, Trash2, Upload, Webhook } from 'lucide-react'
import { toast } from 'sonner'
import { batchDeleteStubs, deleteStub, protocols, type Protocol } from '../../api/client'
import type { StubMapping } from '../../api/types'
import { useMonitor } from '../../monitor/Monitor'
import { Dialog, Method, Pagination, Status } from '../common'
import StubDetails, { callbackStub, endpoint } from './StubDetails'
import StubEditor, { methods } from './StubEditor'
import ProtocolStubs, { ProtocolPicker } from './ProtocolStubs'

const pageSize = 25

export default function StubList() {
  const [params] = useSearchParams()
  const protocol = params.get('protocol')
  if (protocol && Object.keys(protocols).includes(protocol)) {
    return <ProtocolStubs key={protocol} protocol={protocol as Protocol} />
  }
  return <HttpStubs />
}

function HttpStubs() {
  const { stubs, loading, error, refresh } = useMonitor()
  const [params, setParams] = useSearchParams()
  const [page, setPage] = useState(1)
  const [selected, setSelected] = useState<string[]>([])
  const [deletion, setDeletion] = useState<string[]>([])
  const [deleting, setDeleting] = useState(false)
  const [editing, setEditing] = useState<StubMapping | null>(null)
  const query = params.get('q') || ''
  const path = params.get('path')
  const method = path ? null : params.get('method')
  const filter = params.get('filter')
  const stubId = params.get('stub')
  const create = params.get('new')
  const current = stubs.find(s => s.id === stubId)

  const needle = query.trim().toLowerCase()
  const filtered = stubs.filter(stub => {
    if (method && (stub.request.method || 'ANY') !== method) return false
    if (filter === 'unused' && stub.hitCount !== 0) return false
    if (filter === 'callbacks' && !callbackStub(stub)) return false
    if (filter === 'errors' && (stub.response.status < 400 || stub.response.status > 599)) return false
    if (filter === 'scenario' && !stub.scenario) return false
    return !needle || [stub.name, endpoint(stub), stub.id, stub.scenario?.name, stub.response.status]
      .some(value => String(value ?? '').toLowerCase().includes(needle))
  })
  const currentPage = Math.max(1, Math.min(page, Math.ceil(filtered.length / pageSize)))
  const rows = filtered.slice((currentPage - 1) * pageSize, currentPage * pageSize)
  // Only visible records may be deleted, even if live traffic changes the filter results.
  const checked = rows.filter(s => selected.includes(s.id)).map(s => s.id)

  function open(key?: 'new' | 'stub', value?: string) {
    const next = new URLSearchParams(params)
    if (path) {
      next.delete('path')
      next.delete('method')
    }
    next.delete('stub')
    next.delete('new')
    if (key && value) next.set(key, value)
    setParams(next, { replace: !key })
  }

  function changePage(next: number) {
    setPage(next)
    setSelected([])
  }

  function setFilter(key: string, value: string) {
    const next = new URLSearchParams(params)
    if (value) next.set(key, value)
    else next.delete(key)
    changePage(1)
    setParams(next, { replace: true })
  }

  async function remove() {
    setDeleting(true)
    try {
      let count = 1
      if (deletion.length === 1) await deleteStub(deletion[0])
      else count = (await batchDeleteStubs(deletion)).deleted
      toast.success(count === 1 ? 'Stub deleted' : `${count} stubs deleted`)
      setSelected([])
      setDeletion([])
      if (stubId) open()
      await refresh()
    } catch (e) {
      toast.error((e as Error).message)
    } finally {
      setDeleting(false)
    }
  }

  return (
    <div className="page">
      <header className="page-heading">
        <div>
          <h1>Stubs</h1>
          <p>{stubs.length.toLocaleString()} registered HTTP {stubs.length === 1 ? 'stub' : 'stubs'}</p>
        </div>
        <div className="flex flex-wrap gap-2">
          <ProtocolPicker />
          <Link to="/import" className="btn"><Upload size={16} /> Import</Link>
          <button className="btn primary" onClick={() => open('new', 'http')}><Plus size={16} /> New Stub</button>
        </div>
      </header>

      <section className="panel overflow-hidden" aria-label="Registered HTTP stubs">
        <div className="flex flex-wrap items-center gap-2 p-4">
          <label className="relative min-w-0 flex-[1_1_230px]">
            <Search size={16} className="absolute left-3 top-1/2 -translate-y-1/2 text-gray-500" />
            <input type="search" className="field w-full !pl-9" aria-label="Search stubs"
              placeholder="Search by name, endpoint or ID" value={query}
              onChange={e => setFilter('q', e.target.value)} />
          </label>
          <select className="field" aria-label="HTTP method" value={method ?? ''} onChange={e => setFilter('method', e.target.value)}>
            <option value="">All methods</option>
            {methods.map(m => <option key={m}>{m}</option>)}
          </select>
          <select className="field" aria-label="Stub filter" value={filter ?? ''} onChange={e => setFilter('filter', e.target.value)}>
            <option value="">All stubs</option>
            <option value="unused">No hits</option>
            <option value="callbacks">Callback stubs</option>
            <option value="errors">4xx / 5xx responses</option>
            <option value="scenario">Scenario rules</option>
          </select>
          {checked.length > 0 && (
            <button className="btn danger" onClick={() => setDeletion(checked)}>
              <Trash2 size={15} /> Delete {checked.length}
            </button>
          )}
        </div>

        {rows.length === 0 ? (
          <div className="flex flex-col items-center gap-3 border-t px-4 py-14 text-center text-sm text-gray-600">
            <FileJson size={26} className="text-gray-400" />
            {stubs.length > 0 ? <>
              No stubs match these filters.
              <button className="btn" onClick={() => { changePage(1); setParams({}, { replace: true }) }}>Clear filters</button>
            </> : loading ? 'Loading stubs…' : error ? 'Stub registry unavailable.' : <>
              No HTTP stubs registered. Create one or import an OpenAPI spec.
              <button className="btn" onClick={() => open('new', 'http')}><Plus size={16} /> Create stub</button>
            </>}
          </div>
        ) : (
          <>
            <div className="overflow-x-auto">
              <table className="data-table w-full text-left">
                <thead>
                  <tr>
                    <th className="w-10 !pr-0">
                      <input className="size-4 align-middle accent-indigo-600" type="checkbox" aria-label="Select this page"
                        ref={box => { if (box) box.indeterminate = checked.length > 0 && checked.length < rows.length }}
                        checked={checked.length === rows.length}
                        onChange={e => setSelected(e.target.checked ? rows.map(s => s.id) : [])} />
                    </th>
                    <th>Endpoint</th>
                    <th>Response</th>
                    <th className="hidden lg:table-cell">Priority</th>
                    <th className="hidden sm:table-cell">Hits</th>
                    <th className="hidden xl:table-cell">Last hit</th>
                    <th className="w-10" aria-label="Details" />
                  </tr>
                </thead>
                <tbody>
                  {rows.map(stub => (
                    <tr key={stub.id} onClick={() => open('stub', stub.id)} className="cursor-pointer hover:bg-gray-50">
                      <td className="!pr-0" onClick={e => e.stopPropagation()}>
                        <input className="size-4 align-middle accent-indigo-600" type="checkbox"
                          aria-label={`Select ${stub.name || endpoint(stub)}`} checked={checked.includes(stub.id)}
                          onChange={e => setSelected(e.target.checked ? [...checked, stub.id] : checked.filter(id => id !== stub.id))} />
                      </td>
                      <td>
                        <button type="button" className="flex flex-wrap items-center gap-x-3 gap-y-1 text-left"
                          aria-label={`Inspect ${stub.request.method || 'ANY'} ${endpoint(stub)}`}>
                          <Method method={stub.request.method || 'ANY'} />
                          <span className="min-w-0 max-w-[38vw] lg:max-w-[29vw]">
                            <span className="block truncate font-mono text-[13px]" title={endpoint(stub)}>{endpoint(stub)}</span>
                            {(stub.name || callbackStub(stub)) && (
                              <span className="mt-1 flex items-center gap-1.5 text-xs text-gray-600">
                                {callbackStub(stub) && <Webhook size={14} className="shrink-0 text-indigo-600" aria-label="Callback" />}
                                <span className="truncate">{stub.name || 'Callback'}</span>
                              </span>
                            )}
                          </span>
                        </button>
                      </td>
                      <td><Status status={stub.response.status} /></td>
                      <td className="hidden lg:table-cell">{stub.priority}</td>
                      <td className="hidden tabular-nums sm:table-cell">{stub.hitCount.toLocaleString()}</td>
                      <td className="hidden xl:table-cell">{stub.lastHitAt
                        ? new Date(stub.lastHitAt).toLocaleString(undefined, { dateStyle: 'short', timeStyle: 'short' })
                        : 'Never'}</td>
                      <td><ChevronRight size={16} className="text-gray-400" /></td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
            <Pagination total={filtered.length} page={currentPage} pageSize={pageSize} onPage={changePage} />
          </>
        )}
      </section>

      {deletion.length > 0 ? (
        <Dialog title={deletion.length === 1 ? 'Delete stub?' : `Delete ${deletion.length} stubs?`} onClose={() => { if (!deleting) setDeletion([]) }}>
          <p className="text-sm text-gray-600">These rules will stop matching requests. Recorded requests will remain in the journal.</p>
          <ul className="my-4 max-h-52 overflow-y-auto rounded-lg bg-gray-50 p-3 font-mono text-xs">
            {stubs.filter(s => deletion.includes(s.id)).map(s => (
              <li key={s.id} className="break-all py-1">{s.request.method || 'ANY'} {endpoint(s)} {s.name}</li>
            ))}
          </ul>
          <div className="flex justify-end gap-2">
            <button className="btn" disabled={deleting} onClick={() => setDeletion([])}>Cancel</button>
            <button className="btn danger" disabled={deleting} onClick={remove}>{deleting ? 'Deleting…' : 'Delete'}</button>
          </div>
        </Dialog>
      ) : create || editing ? (
        <StubEditor stub={editing} callback={create === 'callback'} path={path} method={params.get('method')}
          onClose={() => { setEditing(null); if (create) open() }}
          onSaved={() => { setEditing(null); if (create) open(); void refresh() }} />
      ) : current ? (
        <StubDetails stub={current} onClose={() => open()} onEdit={() => setEditing(current)} onDelete={() => setDeletion([current.id])} />
      ) : stubId && !loading && !error ? (
        <Dialog title="Stub unavailable" onClose={() => open()}>
          <p className="text-sm text-gray-600">This stub is no longer registered. Its recorded requests are still available in the journal.</p>
          <Link to={`/journal?stub=${encodeURIComponent(stubId)}`} className="btn mt-4">View requests</Link>
        </Dialog>
      ) : null}
    </div>
  )
}
