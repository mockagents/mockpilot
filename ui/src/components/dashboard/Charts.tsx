import { useEffect, useRef, useState } from 'react'
import { Link } from 'react-router-dom'
import {
  ArcElement, CategoryScale, Chart, DoughnutController, Filler, LineController,
  LineElement, LinearScale, PointElement, Tooltip,
} from 'chart.js'
import { buckets, number, statusGroups, timeLabel } from '../../monitor/model'
import { useMonitor } from '../../monitor/Monitor'

Chart.register(ArcElement, CategoryScale, DoughnutController, Filler, LineController,
  LineElement, LinearScale, PointElement, Tooltip)
Chart.defaults.font.family = '"Inter Variable", system-ui, sans-serif'
Chart.defaults.color = '#697387'

const indigo = '#565ae9'
const coral = '#ee6472'
type Bins = ReturnType<typeof buckets>

function shade(canvas: HTMLCanvasElement, color: string) {
  const gradient = canvas.getContext('2d')!.createLinearGradient(0, 0, 0, canvas.parentElement!.clientHeight)
  gradient.addColorStop(0, color + '44')
  gradient.addColorStop(1, color + '03')
  return gradient
}

export function Sparkline({ values, color }: { values: (number | null)[]; color: string }) {
  const ref = useRef<HTMLCanvasElement>(null)
  useEffect(() => {
    const el = ref.current!
    const chart = new Chart(el, {
      type: 'line',
      data: { labels: values.map((_, i) => i), datasets: [{
        data: values, pointRadius: 0, borderColor: color, borderWidth: 1.9, tension: .35, fill: true,
        backgroundColor: shade(el, color),
      }] },
      options: {
        animation: false, maintainAspectRatio: false, events: [],
        scales: { x: { display: false }, y: { display: false, grace: '10%' } },
      },
    })
    return () => chart.destroy()
  }, [values, color])
  return <div className="spark" aria-hidden="true"><canvas ref={ref} /></div>
}

function binLabel(time: number, long: boolean) {
  const date = new Date(time)
  return long ? date.toLocaleDateString('en-US', { month: 'short', day: 'numeric' }) + ' ' + timeLabel(time) : timeLabel(time)
}

export function Traffic({ bins }: { bins: Bins }) {
  const ref = useRef<HTMLCanvasElement>(null)
  const [hide, setHide] = useState('')
  const { updated, filtered } = useMonitor()
  const long = updated - bins[0].time > 86_400_000
  useEffect(() => {
    const el = ref.current!
    const chart = new Chart(el, {
      type: 'line',
      data: {
        labels: bins.map(b => binLabel(b.time, long)),
        datasets: [
          { label: 'Errors', data: bins.map(b => b.errors), borderColor: coral, backgroundColor: coral, hidden: hide === 'Errors', borderWidth: 2 },
          { label: 'Requests', data: bins.map(b => b.total), borderColor: indigo, hidden: hide === 'Requests',
            backgroundColor: shade(el, indigo), fill: true, borderWidth: 2.5 },
        ],
      },
      options: {
        animation: false, maintainAspectRatio: false,
        elements: { line: { cubicInterpolationMode: 'monotone' }, point: { radius: 0, hoverRadius: 4, hoverBorderWidth: 2, hoverBorderColor: 'white', hoverBackgroundColor: ctx => ctx.dataset.borderColor as string } },
        interaction: { mode: 'index', intersect: false },
        plugins: { tooltip: { padding: 12, boxPadding: 6, cornerRadius: 8, usePointStyle: true,
          callbacks: {
            title: items => {
              const i = items[0].dataIndex
              return binLabel(bins[i].time, long) + ' – ' + timeLabel(bins[i + 1]?.time ?? updated)
            },
            labelColor: item => ({ backgroundColor: item.dataset.borderColor as string, borderColor: 'transparent' }),
          } } },
        scales: {
          x: { grid: { display: false }, border: { display: false },
            ticks: { font: { size: 11 }, padding: 7, maxRotation: 0, maxTicksLimit: (el.clientWidth < 420 || long) ? 4 : 7 } },
          y: { beginAtZero: true, suggestedMax: 4, border: { display: false, dash: [4, 4] },
            grid: { color: '#e6e8ef', drawTicks: false },
            ticks: { font: { size: 11 }, precision: 0, padding: 9, maxTicksLimit: 6 } },
        },
      },
    })
    return () => chart.destroy()
  }, [bins, hide, long, updated])
  return <section className="panel traffic">
    <div className="panel-head">
      <h2>Request traffic</h2>
      <div className="chart-key">
        {['Requests', 'Errors'].map((key, i) => <button key={key} aria-pressed={hide !== key}
          onClick={() => setHide(hide === key ? '' : key)}><i style={{ background: i ? coral : indigo }} />{key}</button>)}
      </div>
    </div>
    <div className="chart-area">
      <canvas ref={ref} aria-label="Requests and errors over time" role="img" />
      {!filtered.length && <p className="chart-empty">No traffic in this period</p>}
    </div>
    <table className="sr-only">
      <caption>Traffic by interval</caption>
      <thead><tr><th>Starting at</th><th>Requests</th><th>Errors</th></tr></thead>
      <tbody>{bins.map(b => <tr key={b.time}><td>{binLabel(b.time, long)}</td><td>{b.total}</td><td>{b.errors}</td></tr>)}</tbody>
    </table>
  </section>
}

export function ResponseCodes() {
  const ref = useRef<HTMLCanvasElement>(null)
  const { filtered } = useMonitor()
  const total = filtered.length
  const groups = statusGroups(filtered)
  useEffect(() => {
    const chart = new Chart(ref.current!, {
      type: 'doughnut',
      data: { labels: groups.map(g => g.label), datasets: [{
        data: total ? groups.map(g => g.count) : [1],
        backgroundColor: total ? groups.map(g => g.color) : ['#ecedf4'],
        borderWidth: 0, spacing: total ? 3 : 0, borderRadius: 3,
      }] },
      options: { animation: false, cutout: '78%', maintainAspectRatio: false, events: [] },
    })
    return () => chart.destroy()
  }, [filtered])
  return <section className="panel codes">
    <div className="panel-head"><h2>Response codes</h2></div>
    <div className="codes-body">
      <div className="response-ring">
        <canvas ref={ref} aria-hidden="true" />
        <div><strong>{number(total)}</strong><span>Requests</span></div>
      </div>
      <div className="code-key">
        {groups.map(g => <Link key={g.code} to={`/journal?status=${g.code}`} title={number(g.count) + ' requests'}>
          <i style={{ background: g.color }} />{g.label}
          <strong>{total ? number(100 * g.count / total, 1) + '%' : '—'}</strong>
        </Link>)}
      </div>
    </div>
  </section>
}
