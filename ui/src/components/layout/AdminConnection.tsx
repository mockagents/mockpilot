import { useEffect, useState } from 'react'
import { AUTH_REQUIRED, getApiKey, setApiKey } from '../../api/connection'
import { listStubs } from '../../api/client'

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

  return (
    <div className="p-3 border-t border-gray-700 text-sm">
      <button onClick={() => setOpen(!open)} className="underline">Admin connection</button>
      {open && <form onSubmit={connect} className="mt-3 space-y-2">
        <label htmlFor="admin-key" className="block">Admin API key</label>
        <input id="admin-key" type="password" value={key} onChange={e => setKey(e.target.value)} autoComplete="off" className="w-full rounded p-2 text-gray-900" />
        <p className="text-xs text-gray-400">Stored for this browser tab. Leave empty if authentication is disabled.</p>
        {error && <p role="alert" className="text-xs text-red-300">{error}</p>}
        <button type="submit" disabled={busy} className="rounded bg-blue-600 p-2 disabled:opacity-50">{busy ? 'Connecting…' : 'Connect'}</button>
        <button type="button" className="ml-2 underline" onClick={() => { setApiKey(''); setKey(''); window.location.reload() }}>Forget key</button>
      </form>}
    </div>
  )
}
