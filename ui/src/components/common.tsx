import { useEffect, useId, useRef, type ReactNode } from 'react'
import { CalendarDays, ChevronDown, ChevronLeft, ChevronRight, X } from 'lucide-react'
import { number, ranges, type Range } from '../monitor/model'
import { useMonitor } from '../monitor/Monitor'

export function Dialog({ title, children, drawer, onClose }: {
  title: string; children: ReactNode; drawer?: boolean; onClose: () => void
}) {
  const ref = useRef<HTMLDialogElement>(null)
  const id = useId()
  useEffect(() => {
    const el = ref.current!
    el.showModal()
    el.querySelector<HTMLInputElement>('input[type="search"]')?.focus()
    return () => el.close()
  }, [])
  return (
    <dialog ref={ref} className={drawer ? 'modal drawer' : 'modal'} aria-labelledby={id}
      onCancel={e => { e.preventDefault(); onClose() }}
      onClick={e => { if (e.target === ref.current) onClose() }}>
      <div className="modal-inner">
        <div className="modal-heading">
          <h2 id={id}>{title}</h2>
          <button type="button" onClick={onClose} className="icon-btn" aria-label="Close"><X size={19} /></button>
        </div>
        <div className="modal-body">{children}</div>
      </div>
    </dialog>
  )
}

export function Method({ method }: { method: string }) {
  return <span className="method" data-method={method}>{method === 'WEBSOCKET' ? 'WS' : method}</span>
}

export function Status({ status }: { status?: number | null }) {
  return status
    ? <span className="status" data-code={Math.floor(status / 100)}><i />{status}</span>
    : <span className="muted" title="No recorded status">—</span>
}

export function Pagination({ total, page, pageSize, onPage }: {
  total: number; page: number; pageSize: number; onPage: (n: number) => void
}) {
  if (total <= pageSize) return null
  return <div className="pagination">
    <span>{number((page - 1) * pageSize + 1)}–{number(Math.min(page * pageSize, total))} of {number(total)}</span>
    <button className="btn" disabled={page <= 1} onClick={() => onPage(page - 1)} aria-label="Previous page"><ChevronLeft size={16} /></button>
    <button className="btn" disabled={page * pageSize >= total} onClick={() => onPage(page + 1)} aria-label="Next page"><ChevronRight size={16} /></button>
  </div>
}

export function RangePicker() {
  const { range, setRange } = useMonitor()
  return <label className="range btn"><CalendarDays size={16} />
    <select aria-label="Time period" value={range} onChange={e => setRange(e.target.value as Range)}>
      {Object.entries(ranges).map(([id, label]) => <option key={id} value={id}>{label}</option>)}
    </select>
    <ChevronDown size={15} />
  </label>
}
