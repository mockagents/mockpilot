import { useEffect, useState } from 'react'
import { AUTH_REQUIRED, getApiKey, setApiKey } from '../../api/connection'
import { listStubs } from '../../api/client'

import { ChevronDown, Server } from 'lucide-react'
import { useMonitor } from '../../monitor/Monitor'
import { Dialog } from '../common'

export default function AdminConnection() {
  const [open, setOpen] = useState(false)
  const [key, setKey] = useState('')
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)

  useEffect(() => {
    const show = () => { setOpen(true); setError('An admin API key is required.') }
    window.addEventListener(AUTH_REQUIRED, show)
    return () => window.removeEventListener(AUTH_REQUIRED, show)
  }, [])

  async function connect(event: React.FormEvent) {
    event.preventDefault()
    setBusy(true)
    setError('')
    const previous = getApiKey()
    setApiKey(key)
    try {
      await listStubs()
      setKey('')
      window.location.reload()
    } catch {
      setApiKey(previous)
      setError('Connection failed. Check the API key and server availability.')
    } finally { setBusy(false) }
  }

  const { status, version, updated, error: offline } = useMonitor()
  const host = new URL(window.location.origin).host
  return <>
    <button className="server-picker" title="Admin connection" onClick={() => setOpen(true)}>
      <Server size={17} /> <span>{host}</span> <ChevronDown size={14} />
    </button>
    {open && <Dialog title="Admin connection" onClose={() => { setOpen(false); setKey('') }}>
      <form onSubmit={connect} className="space-y-4">
        <div className="details-box">
          <strong>{host}</strong>{version && <span> · MockPilot v{version}</span>}
          <p className="muted mt-1">Admin API {offline ? 'unavailable' : updated ? 'connected' : 'connecting'} · Event stream {status}</p>
        </div>
        <label htmlFor="admin-key" className="block">Admin API key</label>
        <input id="admin-key" type="password" value={key} onChange={e => setKey(e.target.value)} autoComplete="off" className="field w-full !mt-2" />
        <p className="muted">Stored for this browser tab. Leave empty if authentication is disabled.</p>
        {error && <p role="alert" className="text-red-700">{error}</p>}
        <button type="submit" disabled={busy} className="btn primary">{busy ? 'Connecting…' : 'Connect'}</button>
        <button type="button" className="ml-2 underline" onClick={() => { setApiKey(''); setKey(''); window.location.reload() }}>Forget key</button>
      </form>
    </Dialog>}
  </>
}
