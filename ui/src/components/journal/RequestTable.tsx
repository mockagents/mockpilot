import { useSearchParams } from 'react-router-dom'
import { ChevronRight, Webhook } from 'lucide-react'
import type { ServeEvent } from '../../api/types'
import { isCallback, isMiss, number, outcome, pathOf, responseIssue, stubLabel, timeLabel } from '../../monitor/model'
import { useMonitor } from '../../monitor/Monitor'
import { Method, Status } from '../common'

export function RequestTable({ events }: { events: ServeEvent[] }) {
  const { byId, updated } = useMonitor()
  const [params, setParams] = useSearchParams()
  function open(id: string) {
    const next = new URLSearchParams(params)
    next.set('event', id)
    setParams(next)
  }
  return <div className="overflow-x-auto">
    <table className="data-table requests">
      <thead><tr>
        <th>Method</th><th>Endpoint</th><th>Status</th><th className="stub-col">Matched stub</th>
        <th className="duration">Latency</th><th className="time">Time</th><th aria-label="Details" />
      </tr></thead>
      <tbody>
        {events.map(e => {
          const stub = byId.get(e.stubId || '')
          const path = pathOf(e.request.url)
          const date = new Date(e.timestamp)
          const label = stub ? stubLabel(stub) : e.wasMatched && e.stubId ? e.stubId.slice(0, 8) : outcome(e)
          return <tr key={e.id} onClick={() => open(e.id)}>
            <td><Method method={e.request.method} /></td>
            <td><button className="path" title={path} aria-label={`Inspect ${e.request.method} ${path} at ${timeLabel(e.timestamp, true)}`}>
              <code className="truncate">{path}</code>
              {isCallback(e, stub) && <Webhook size={14} className="shrink-0 text-indigo-600" aria-label="Callback" />}
            </button></td>
            <td><Status status={e.response?.status} />{responseIssue(e) && <span className="issue-tag">Render error</span>}</td>
            <td className="stub-col"><div className={isMiss(e) ? 'miss' : ''} title={label}>{label}</div></td>
            <td className="duration">{e.durationMs == null ? '—' : number(e.durationMs) + ' ms'}</td>
            <td className="time" title={date.toLocaleString()}>
              {date.toDateString() !== new Date(updated).toDateString() &&
                <span>{date.toLocaleDateString('en-US', { month: 'short', day: 'numeric' })} </span>}
              {timeLabel(e.timestamp, true)}
            </td>
            <td><ChevronRight size={16} /></td>
          </tr>
        })}
      </tbody>
    </table>
  </div>
}
