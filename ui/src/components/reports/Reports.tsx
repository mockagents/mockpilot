import { useEffect, useMemo, useState } from 'react'
import { Download, FileJson, FileText, ShieldCheck } from 'lucide-react'
import { useMonitor } from '../../monitor/Monitor'
import { number, stubLabel } from '../../monitor/model'
import { Method, Pagination, RangePicker } from '../common'
import { buildReport, downloadReport, trafficFilters, type Traffic } from './report'

const pageSize = 15

function duration(ms: number | null) {
  return ms === null ? '—' : `${number(ms, 1)} ms`
}

export default function Reports() {
  const { range, events, total, byId, stubs, updated, loading, error } = useMonitor()
  const [traffic, setTraffic] = useState<Traffic>('all')
  const [stubId, setStubId] = useState('')
  const [page, setPage] = useState(1)
  const [includePaths, setIncludePaths] = useState(false)
  useEffect(() => { setPage(1) }, [range, traffic, stubId])

  const { report, statuses, paths } = useMemo(
    () => buildReport({ events, total, updated, range, byId }, traffic, stubId, includePaths),
    [events, total, updated, range, byId, traffic, stubId, includePaths],
  )
  const { scope, summary, endpoints } = report
  const current = Math.min(page, Math.max(1, Math.ceil(endpoints.length / pageSize)))
  const offset = (current - 1) * pageSize
  const hasData = summary.requests > 0
  const stats = [
    ['Requests', number(summary.requests)],
    ['Match rate', summary.matchRatePercent === null ? '—' : number(summary.matchRatePercent, 2) + '%'],
    ['Errors', number(summary.errors)],
    ['Callbacks', number(summary.callbacks)],
    ['P95 latency', duration(summary.p95Ms)],
  ]

  return (
    <div className="page">
      <header className="page-heading">
        <div>
          <h1>Reports</h1>
          <p>Compare outcomes and response times across endpoints.</p>
        </div>
        <div className="flex flex-wrap gap-2">
          <button className="btn" disabled={!hasData} onClick={() => downloadReport(report, 'json')}>
            <FileJson size={16} /> Download JSON
          </button>
          <button className="btn primary" disabled={!hasData} onClick={() => downloadReport(report, 'csv')}>
            <Download size={16} /> Download CSV
          </button>
        </div>
      </header>

      <section className="panel overflow-hidden" aria-label="Report preview">
        <div className="flex flex-wrap items-center gap-2 border-b px-5 py-4">
          <RangePicker />
          <select className="field" aria-label="Request type" value={traffic}
            onChange={e => {
              setTraffic(e.target.value as Traffic)
              if (e.target.value === 'unmatched') setStubId('')
            }}>
            {Object.entries(trafficFilters).map(([key, value]) => <option key={key} value={key}>{value}</option>)}
          </select>
          <select className="field min-w-0 max-w-full flex-1 basis-48 truncate sm:max-w-sm" aria-label="Stub"
            disabled={traffic === 'unmatched'} value={stubId} onChange={e => setStubId(e.target.value)}>
            <option value="">All stubs</option>
            {stubId && !byId.has(stubId) && <option value={stubId}>Removed stub · {stubId.slice(0, 8)}</option>}
            {stubs.map(stub => <option key={stub.id} value={stub.id}>
              {stub.request.method || 'ANY'} {stubLabel(stub)} · {stub.id.slice(0, 8)}
            </option>)}
          </select>
          {updated > 0 && <span className="ml-auto text-xs text-gray-600">As of {new Date(updated).toLocaleString()}</span>}
        </div>

        <div className="space-y-5 p-5">
          <dl className="grid grid-cols-2 gap-4 sm:grid-cols-3 lg:grid-cols-5">
            {stats.map(([label, value]) => (
              <div key={label}>
                <dt className="text-[13px] font-medium text-gray-600">{label}</dt>
                <dd className="mt-1 text-2xl font-semibold tabular-nums tracking-tight">{updated ? value : '—'}</dd>
              </div>
            ))}
          </dl>
          {hasData && (
            <div className="space-y-3" aria-label="Response status distribution">
              <div className="flex h-2.5 overflow-hidden rounded-full bg-gray-100" aria-hidden="true">
                {statuses.map(s => <span key={s.code} style={{ width: (100 * s.count / summary.requests) + '%', background: s.color }} />)}
              </div>
              <ul className="flex flex-wrap gap-x-6 gap-y-2 text-xs text-gray-600">
                {statuses.map(s => <li key={s.code} className="flex items-center gap-2">
                  <span className="size-2 rounded-full" style={{ background: s.color }} />
                  {s.label} <strong className="font-semibold text-gray-900">{number(s.count)}</strong>
                </li>)}
              </ul>
            </div>
          )}
          <label className="flex flex-wrap items-center gap-2 text-[13px] font-medium">
            <input type="checkbox" className="size-4 accent-indigo-600" checked={includePaths} onChange={e => setIncludePaths(e.target.checked)} />
            Include endpoint paths in downloads
            <span className="text-xs font-normal text-gray-600">Paths can contain personal data. Query strings, headers and bodies are always excluded.</span>
          </label>
          {updated > 0 && <p className={`text-xs leading-5 ${scope.partial ? 'text-amber-800' : 'text-gray-600'}`}>
            {scope.partial && <strong>Partial report. </strong>}
            Filters apply to the latest {number(scope.scanned)} of {number(scope.retained)} retained requests
            {' '}(limit {number(scope.limit)}). Latency uses {number(summary.timed)} timed requests.
          </p>}
        </div>
      </section>

      <section className="panel overflow-hidden" aria-labelledby="endpoints">
        <div className="flex flex-wrap items-center justify-between gap-2 px-5 py-4">
          <h2 id="endpoints" className="font-semibold">Endpoint breakdown</h2>
          <span className="text-xs text-gray-600">Most errors first</span>
        </div>
        {hasData ? (
          <>
            <div className="overflow-x-auto">
              <table className="data-table w-full text-left tabular-nums">
                <thead><tr>
                  <th>Ref</th><th>Endpoint</th><th>Requests</th><th>Matched</th>
                  <th>Errors</th><th>Callbacks</th><th>Mean</th><th>P95</th>
                </tr></thead>
                <tbody>
                  {endpoints.slice(offset, offset + pageSize).map((row, i) => (
                    <tr key={row.endpoint}>
                      <td className="font-mono text-xs text-gray-500">{row.endpoint}</td>
                      <td>
                        <div className="flex items-center gap-2">
                          <Method method={row.method} />
                          <code className="max-w-[32vw] truncate text-[13px] lg:max-w-[21vw]" title={paths[offset + i]}>
                            {paths[offset + i] || 'Unknown path'}
                          </code>
                        </div>
                      </td>
                      <td>{number(row.requests)}</td>
                      <td>{number(row.matched)}</td>
                      <td><span className={row.errors ? 'font-semibold text-rose-700' : 'text-gray-500'}>{number(row.errors)}</span></td>
                      <td>{number(row.callbacks)}</td>
                      <td className="whitespace-nowrap">{duration(row.meanMs)}</td>
                      <td className="whitespace-nowrap">{duration(row.p95Ms)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
            <Pagination total={endpoints.length} page={current} pageSize={pageSize} onPage={setPage} />
            <p className="flex items-start gap-2 border-t px-5 py-4 text-xs leading-5 text-gray-600">
              <ShieldCheck size={16} className="mt-0.5 shrink-0" />
              Downloads include all {number(endpoints.length)} endpoint groups. {includePaths ? 'Each row includes its endpoint path.' : 'Each row uses a reference in place of the endpoint path.'}
            </p>
          </>
        ) : (
          <div className="flex flex-col items-center gap-3 border-t px-4 py-12 text-center text-sm text-gray-600">
            <FileText size={26} className="text-gray-400" />
            {loading ? 'Preparing report…' : error ? 'Report unavailable.' : total
              ? 'No requests match these filters. Try a different time period, request type or stub.'
              : 'Send a request to MockPilot to generate your first report.'}
          </div>
        )}
      </section>
    </div>
  )
}
