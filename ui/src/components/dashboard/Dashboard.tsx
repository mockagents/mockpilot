import { useEffect, useState, useCallback, useRef } from 'react'
import { Activity, FileJson, ScrollText, Clock, Wifi, WifiOff } from 'lucide-react'
import * as api from '../../api/client'
import type { ServeEvent, VersionInfo } from '../../api/types'
import { useWebSocket, type ConnectionStatus, type WebSocketEvent } from '../../hooks/useWebSocket'

export default function Dashboard() {
  const [version, setVersion] = useState<VersionInfo | null>(null)
  const [stubCount, setStubCount] = useState(0)
  const [journalCount, setJournalCount] = useState(0)
  const [recentEvents, setRecentEvents] = useState<ServeEvent[]>([])
  const [error, setError] = useState<string | null>(null)
  const wsConnectedRef = useRef(false)

  // Load data via REST API (used for initial load and polling fallback)
  const loadData = useCallback(async () => {
    try {
      const [ver, stubs, journal, events] = await Promise.all([
        api.getVersion(),
        api.listStubs(),
        api.getJournalCount(),
        api.getJournal(20, 0),
      ])
      setVersion(ver)
      setStubCount(stubs.total)
      setJournalCount(journal.count)
      setRecentEvents(events.events)
      setError(null)
    } catch {
      setError('Failed to connect to MockPilot server')
    }
  }, [])

  // Handle incoming WebSocket events
  const handleWsMessage = useCallback((event: WebSocketEvent) => {
    const { type, data } = event

    switch (type) {
      case 'stub_matched':
      case 'stub_unmatched': {
        // Prepend to live request log as a ServeEvent
        const serveEvent: ServeEvent = {
          id: (data.id as string) || crypto.randomUUID(),
          stubId: data.stubId as string | undefined,
          request: {
            method: (data.method as string) || 'GET',
            url: (data.url as string) || '/',
            headers: (data.requestHeaders as Record<string, string>) || {},
            queryParams: (data.queryParams as Record<string, string>) || {},
            body: data.requestBody as string | undefined,
          },
          response: data.status
            ? {
                status: data.status as number,
                headers: (data.responseHeaders as Record<string, string>) || {},
                body: data.responseBody as string | undefined,
              }
            : undefined,
          wasMatched: type === 'stub_matched',
          timestamp: event.timestamp || new Date().toISOString(),
          durationMs: data.durationMs as number | undefined,
        }
        setRecentEvents((prev) => [serveEvent, ...prev].slice(0, 20))
        setJournalCount((prev) => prev + 1)
        break
      }

      case 'stub_created':
        setStubCount((prev) => prev + 1)
        break

      case 'stub_deleted':
        setStubCount((prev) => Math.max(0, prev - 1))
        break

      case 'stub_updated':
        // Count stays the same, but could trigger a refresh
        break

      case 'stubs_reset':
        setStubCount(0)
        setJournalCount(0)
        setRecentEvents([])
        break

      case 'journal_cleared':
        setJournalCount(0)
        setRecentEvents([])
        break

      default:
        break
    }
  }, [])

  const { status: wsStatus } = useWebSocket({
    onMessage: handleWsMessage,
  })

  // Track WS connection status for polling logic
  useEffect(() => {
    wsConnectedRef.current = wsStatus === 'connected'
  }, [wsStatus])

  // Initial data load
  useEffect(() => {
    loadData()
  }, [loadData])

  // Polling fallback: only poll when WebSocket is not connected
  useEffect(() => {
    const interval = setInterval(() => {
      if (!wsConnectedRef.current) {
        loadData()
      }
    }, 3000)
    return () => clearInterval(interval)
  }, [loadData])

  return (
    <div className="p-6">
      <div className="flex items-center justify-between mb-6">
        <h1 className="text-2xl font-bold">Dashboard</h1>
        <ConnectionIndicator status={wsStatus} />
      </div>

      {error && (
        <div className="bg-red-50 border border-red-200 text-red-700 px-4 py-3 rounded-lg mb-6">
          {error}
        </div>
      )}

      {/* Stats cards */}
      <div className="grid grid-cols-1 md:grid-cols-4 gap-4 mb-8">
        <StatCard
          icon={<Activity className="w-5 h-5 text-green-500" />}
          label="Status"
          value={version ? 'Running' : 'Offline'}
          sub={version ? `v${version.version}` : ''}
        />
        <StatCard
          icon={<FileJson className="w-5 h-5 text-blue-500" />}
          label="Active Stubs"
          value={stubCount.toString()}
        />
        <StatCard
          icon={<ScrollText className="w-5 h-5 text-purple-500" />}
          label="Journal Entries"
          value={journalCount.toString()}
        />
        <StatCard
          icon={<Clock className="w-5 h-5 text-orange-500" />}
          label="Matched Rate"
          value={
            recentEvents.length > 0
              ? `${Math.round((recentEvents.filter((e) => e.wasMatched).length / recentEvents.length) * 100)}%`
              : 'N/A'
          }
        />
      </div>

      {/* Live request log */}
      <div className="bg-white rounded-lg shadow">
        <div className="px-4 py-3 border-b flex items-center justify-between">
          <h2 className="font-semibold">Recent Requests</h2>
          <span className="text-xs text-gray-400">
            {wsStatus === 'connected' ? 'Live via WebSocket' : 'Polling every 3s'}
          </span>
        </div>
        <div className="overflow-x-auto">
          <table className="w-full text-sm">
            <thead className="bg-gray-50 text-left text-xs text-gray-500 uppercase">
              <tr>
                <th className="px-4 py-2">Status</th>
                <th className="px-4 py-2">Method</th>
                <th className="px-4 py-2">URL</th>
                <th className="px-4 py-2">Response</th>
                <th className="px-4 py-2">Time</th>
                <th className="px-4 py-2">Duration</th>
              </tr>
            </thead>
            <tbody>
              {recentEvents.length === 0 ? (
                <tr>
                  <td colSpan={6} className="px-4 py-8 text-center text-gray-400">
                    No requests yet. Send a request to your mock server.
                  </td>
                </tr>
              ) : (
                recentEvents.map((event) => (
                  <tr key={event.id} className="border-t hover:bg-gray-50">
                    <td className="px-4 py-2">
                      <span
                        className={`inline-block w-2 h-2 rounded-full ${
                          event.wasMatched ? 'bg-green-500' : 'bg-red-500'
                        }`}
                      />
                    </td>
                    <td className="px-4 py-2">
                      <span className="font-mono text-xs font-medium px-1.5 py-0.5 rounded bg-gray-100">
                        {event.request.method}
                      </span>
                    </td>
                    <td className="px-4 py-2 font-mono text-xs max-w-md truncate">
                      {event.request.url}
                    </td>
                    <td className="px-4 py-2">
                      {event.response ? (
                        <span
                          className={`text-xs font-medium ${
                            event.response.status < 300
                              ? 'text-green-600'
                              : event.response.status < 400
                                ? 'text-yellow-600'
                                : 'text-red-600'
                          }`}
                        >
                          {event.response.status}
                        </span>
                      ) : (
                        <span className="text-xs text-gray-400">404</span>
                      )}
                    </td>
                    <td className="px-4 py-2 text-xs text-gray-500">
                      {new Date(event.timestamp).toLocaleTimeString()}
                    </td>
                    <td className="px-4 py-2 text-xs text-gray-500">
                      {event.durationMs != null ? `${event.durationMs}ms` : '-'}
                    </td>
                  </tr>
                ))
              )}
            </tbody>
          </table>
        </div>
      </div>
    </div>
  )
}

function ConnectionIndicator({ status }: { status: ConnectionStatus }) {
  const config = {
    connected: {
      icon: <Wifi className="w-4 h-4" />,
      color: 'text-green-600 bg-green-50 border-green-200',
      label: 'Live',
    },
    connecting: {
      icon: <Wifi className="w-4 h-4 animate-pulse" />,
      color: 'text-yellow-600 bg-yellow-50 border-yellow-200',
      label: 'Connecting',
    },
    disconnected: {
      icon: <WifiOff className="w-4 h-4" />,
      color: 'text-red-600 bg-red-50 border-red-200',
      label: 'Disconnected',
    },
  }

  const { icon, color, label } = config[status]

  return (
    <div className={`flex items-center gap-1.5 px-2.5 py-1 rounded-full text-xs font-medium border ${color}`}>
      {icon}
      {label}
    </div>
  )
}

function StatCard({
  icon,
  label,
  value,
  sub,
}: {
  icon: React.ReactNode
  label: string
  value: string
  sub?: string
}) {
  return (
    <div className="bg-white rounded-lg shadow p-4">
      <div className="flex items-center gap-3 mb-2">
        {icon}
        <span className="text-sm text-gray-500">{label}</span>
      </div>
      <div className="text-2xl font-bold">{value}</div>
      {sub && <div className="text-xs text-gray-400 mt-1">{sub}</div>}
    </div>
  )
}
