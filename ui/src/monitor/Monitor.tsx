import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from 'react'
import { getVersion, listStubs } from '../api/client'
import type { StubMapping } from '../api/types'
import { useWebSocket } from '../hooks/useWebSocket'
import { inRange, type Range } from './model'
import { readSnapshot, type Snapshot } from './snapshot'

function useData() {
  const [range, setRange] = useState<Range>('24h')
  const [paused, setPaused] = useState(false)
  const [loading, setLoading] = useState(true)
  const [refreshing, setRefreshing] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [stubs, setStubs] = useState<StubMapping[]>([])
  const [snapshot, setSnapshot] = useState<Snapshot>({ events: [], total: 0 })
  const [updated, setUpdated] = useState(0)
  const [version, setVersion] = useState('')
  const previous = useRef<Snapshot | undefined>(undefined)
  const running = useRef<Promise<void> | null>(null)
  const queued = useRef(false)
  const refresh = useCallback(async (poll = false) => {
    if (running.current) {
      if (!poll) queued.current = true
      return running.current
    }
    running.current = (async () => {
      setRefreshing(true)
      do {
        queued.current = false
        try {
          const [next, catalog] = await Promise.all([readSnapshot(poll ? previous.current : undefined), listStubs()])
          previous.current = next
          setSnapshot(next)
          setStubs(catalog.stubs)
          setUpdated(Date.now())
          setError(null)
        } catch (err) {
          setError(err instanceof Error && err.message.includes('API key')
            ? 'An admin API key is required.' : 'Could not refresh the MockPilot journal and stubs.')
        } finally {
          setLoading(false)
        }
        poll = false
      } while (queued.current)
      setRefreshing(false)
      running.current = null
    })()
    return running.current
  }, [])

  const { status } = useWebSocket({
    onMessage: e => {
      if (paused || document.hidden) return
      if (e.type === 'ready' && !previous.current) return
      void refresh()
    },
  })
  useEffect(() => {
    void getVersion().then(v => setVersion(v.version)).catch(() => {})
  }, [])
  useEffect(() => {
    if (paused) return
    const sync = () => { if (!document.hidden) void refresh(true) }
    sync()
    const interval = window.setInterval(sync, 5000)
    document.addEventListener('visibilitychange', sync)
    return () => {
      window.clearInterval(interval)
      document.removeEventListener('visibilitychange', sync)
    }
  }, [paused, refresh])

  const byId = useMemo(() => new Map(stubs.map(s => [s.id, s])), [stubs])
  const filtered = useMemo(() => inRange(snapshot.events, range, updated), [snapshot.events, range, updated])
  return { ...snapshot, stubs, byId, range, setRange, paused, setPaused, status, loading, refreshing, error, updated, filtered, version, refresh: () => refresh() }
}

const Monitor = createContext<ReturnType<typeof useData> | null>(null)
export function MonitorProvider({ children }: { children: ReactNode }) {
  const value = useData()
  return <Monitor.Provider value={value}>{children}</Monitor.Provider>
}
export function useMonitor() {
  const monitor = useContext(Monitor)
  if (!monitor) throw new Error('Missing monitor context')
  return monitor
}
