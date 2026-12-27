import { Link } from 'react-router-dom'
import { Activity, ArrowRight, CircleAlert, CircleCheck, FileDown, Timer } from 'lucide-react'
import { buckets, metrics, number, windowStart } from '../../monitor/model'
import { useMonitor } from '../../monitor/Monitor'
import { RangePicker } from '../common'
import { RequestTable } from '../journal/RequestTable'
import { ResponseCodes, Sparkline, Traffic } from './Charts'

export default function Dashboard() {
  const { filtered, range, updated, stubs, loading, error } = useMonitor()
  const stats = metrics(filtered)
  const start = windowStart(range, updated, filtered)
  const trend = buckets(filtered, start, updated, 24)
  const cards = [
    { label: 'Total requests', icon: Activity, color: '#565ae9', key: 'total', href: '/journal' },
    { label: 'Match rate', icon: CircleCheck, color: '#0ca786', key: 'matchRate', href: '/journal?result=matched' },
    { label: 'Avg. latency', icon: Timer, color: '#3886ee', key: 'mean', href: '/journal?sort=slowest' },
    { label: 'Errors', icon: CircleAlert, color: '#ee5867', key: 'errors', href: '/errors' },
  ] as const

  return <div className="page dashboard">
    <header className="page-heading">
      <h1>Dashboard</h1>
      <div className="actions">
        <RangePicker />
        <Link className="btn primary" to="/reports"><FileDown size={16} /> Generate report</Link>
      </div>
    </header>
    <div className="metric-grid">
      {cards.map(({ label, icon: Icon, color, key, href }) => <Link className="panel metric" key={key} to={href}>
        <h2><Icon size={17} style={{ color }} />{label}</h2>
        <div className="metric-value">
          <strong>{updated ? number(stats[key], key === 'matchRate' ? 1 : 0) : '—'}
            {updated > 0 && stats[key] != null && (key === 'matchRate' ? '%' : key === 'mean' ? <span> ms</span> : null)}</strong>
          {stats.total > 0 && <Sparkline values={trend.map(b => b[key])} color={color} />}
        </div>
      </Link>)}
    </div>
    <div className="charts">
      <Traffic bins={buckets(filtered, start, updated, 48)} />
      <ResponseCodes />
    </div>
    <section className="panel overflow-hidden">
      <div className="panel-head">
        <h2>Recent requests</h2>
        <Link className="text-link" to="/journal">View all <ArrowRight size={15} /></Link>
      </div>
      {filtered.length ? <RequestTable events={filtered.slice(0, 8)} /> : <div className="empty">
        {loading ? 'Loading requests…' : error ? 'Journal unavailable.' : stubs.length
          ? 'No requests in this period. Send a request to your mock server or change the time period.'
          : <>Register a stub to start monitoring your mock server. <Link className="btn" to="/stubs?new=http">Create stub</Link></>}
      </div>}
    </section>
  </div>
}
