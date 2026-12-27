import { useState } from 'react'
import { RefreshCw, Trash2 } from 'lucide-react'
import { toast } from 'sonner'
import { resetAll } from '../../api/client'
import { useMonitor } from '../../monitor/Monitor'
import { number } from '../../monitor/model'
import { Dialog } from '../common'

export default function SettingsPanel() {
  const { version, stubs, total, status, refresh, refreshing, paused, setPaused, updated, error } = useMonitor()
  const [confirm, setConfirm] = useState(false)
  const [busy, setBusy] = useState(false)
  async function reset() {
    setBusy(true)
    try {
      await resetAll()
      setConfirm(false)
      await refresh()
      toast.success('Server reset')
    } catch { toast.error('Reset failed. Check the server connection.') }
    finally { setBusy(false) }
  }
  const rows = [
    ['Server', version ? 'MockPilot v' + version : 'MockPilot'],
    ['Admin origin', window.location.origin],
    ['Event stream', status],
    ['HTTP stubs', updated ? number(stubs.length) : '—'],
    ['Retained journal entries', updated ? number(total) : '—'],
    ['Last successful refresh', updated ? new Date(updated).toLocaleString() : '—'],
  ]
  return <div className="page max-w-3xl">
    <header className="page-heading"><h1>Settings</h1>
      <button className="btn" disabled={refreshing} onClick={() => void refresh()}><RefreshCw size={15} /> Refresh</button>
    </header>
    <section className="panel p-5">
      <h2>Server Information</h2>
      <dl className="divide-y mt-3">
        {rows.map(([label, value]) => <div key={label} className="flex flex-wrap justify-between gap-2 py-3">
          <dt className="muted">{label}</dt><dd className="text-[13px] font-medium break-all">{value}</dd>
        </div>)}
      </dl>
    </section>
    <section className="panel p-5">
      <h2>Monitoring</h2>
      <label className="flex gap-2 items-center my-3">
        <input type="checkbox" className="size-4 accent-indigo-600" checked={!paused} onChange={e => setPaused(!e.target.checked)} />
        Refresh every five seconds while this tab is visible
      </label>
      <p className="muted">The dashboard uses recorded HTTP requests and WebSocket exchanges. MockPilot currently skips journal recording for dedicated SSE, gRPC and GraphQL responses.</p>
    </section>
    <section className="panel p-5">
      <h2>Reset server</h2>
      <p className="muted my-3">Delete all stubs, contracts and journal entries, reset scenario states and stop recording.</p>
      <button className="btn danger" disabled={!!error || !updated} onClick={() => setConfirm(true)}><Trash2 size={15} /> Reset server</button>
    </section>
    {confirm && <Dialog title="Reset the entire server?" onClose={() => !busy && setConfirm(false)}>
      <p>All protocols on {window.location.host} will lose their stubs, contracts and journal history. Recording will stop and scenario states will reset. This cannot be undone.</p>
      <div className="actions mt-5 justify-end">
        <button className="btn" disabled={busy} onClick={() => setConfirm(false)}>Cancel</button>
        <button className="btn danger" disabled={busy} onClick={reset}>{busy ? 'Resetting…' : 'Reset server'}</button>
      </div>
    </Dialog>}
  </div>
}
