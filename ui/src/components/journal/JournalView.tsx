import { useEffect, useState } from 'react'
import { Trash2, RefreshCw, ChevronDown, ChevronUp } from 'lucide-react'
import { useJournalStore } from '../../stores/journalStore'
import type { ServeEvent } from '../../api/types'
import { toast } from 'sonner'

export default function JournalView() {
  const { events, total, loading, fetchEvents, clearJournal } = useJournalStore()
  const [expandedId, setExpandedId] = useState<string | null>(null)

  useEffect(() => { fetchEvents() }, [])

  return (
    <div className="p-6">
      <div className="flex items-center justify-between mb-6">
        <div>
          <h1 className="text-2xl font-bold">Request Journal</h1>
          <p className="text-sm text-gray-500 mt-1">{total} total entries</p>
        </div>
        <div className="flex gap-2">
          <button
            onClick={() => fetchEvents()}
            className="flex items-center gap-1 px-3 py-2 border rounded-lg text-sm hover:bg-gray-50"
          >
            <RefreshCw className="w-4 h-4" /> Refresh
          </button>
          <button
            onClick={async () => {
              if (confirm('Clear all journal entries?')) {
                await clearJournal()
                toast.success('Journal cleared')
              }
            }}
            className="flex items-center gap-1 px-3 py-2 border border-red-200 text-red-600 rounded-lg text-sm hover:bg-red-50"
          >
            <Trash2 className="w-4 h-4" /> Clear
          </button>
        </div>
      </div>

      <div className="bg-white rounded-lg shadow">
        {loading ? (
          <div className="p-8 text-center text-gray-400">Loading...</div>
        ) : events.length === 0 ? (
          <div className="p-8 text-center text-gray-400">
            No requests recorded yet.
          </div>
        ) : (
          <div className="divide-y">
            {events.map((event) => (
              <EventRow
                key={event.id}
                event={event}
                expanded={expandedId === event.id}
                onToggle={() => setExpandedId(expandedId === event.id ? null : event.id)}
              />
            ))}
          </div>
        )}
      </div>
    </div>
  )
}

function EventRow({ event, expanded, onToggle }: { event: ServeEvent; expanded: boolean; onToggle: () => void }) {
  return (
    <div>
      <div
        className="flex items-center gap-4 px-4 py-3 cursor-pointer hover:bg-gray-50"
        onClick={onToggle}
      >
        <span className={`w-2 h-2 rounded-full flex-shrink-0 ${event.wasMatched ? 'bg-green-500' : 'bg-red-500'}`} />
        <span className="font-mono text-xs font-medium px-1.5 py-0.5 rounded bg-gray-100 flex-shrink-0">
          {event.request.method}
        </span>
        <span className="font-mono text-sm truncate flex-1">{event.request.url}</span>
        {event.response && (
          <span className={`text-xs font-medium flex-shrink-0 ${event.response.status < 300 ? 'text-green-600' : 'text-red-600'}`}>
            {event.response.status}
          </span>
        )}
        <span className="text-xs text-gray-400 flex-shrink-0">
          {event.durationMs != null ? `${event.durationMs}ms` : ''}
        </span>
        <span className="text-xs text-gray-400 flex-shrink-0">
          {new Date(event.timestamp).toLocaleTimeString()}
        </span>
        {expanded ? <ChevronUp className="w-4 h-4 text-gray-400" /> : <ChevronDown className="w-4 h-4 text-gray-400" />}
      </div>

      {expanded && (
        <div className="px-4 py-3 bg-gray-50 border-t grid grid-cols-2 gap-4">
          <div>
            <h4 className="text-xs font-semibold text-gray-500 uppercase mb-2">Request</h4>
            <div className="text-xs space-y-1">
              <div><span className="text-gray-500">URL:</span> <span className="font-mono">{event.request.url}</span></div>
              <div><span className="text-gray-500">Method:</span> {event.request.method}</div>
              {Object.entries(event.request.headers).map(([k, v]) => (
                <div key={k}><span className="text-gray-500">{k}:</span> {v}</div>
              ))}
              {event.request.body && (
                <div className="mt-2">
                  <span className="text-gray-500">Body:</span>
                  <pre className="mt-1 p-2 bg-white rounded border text-xs overflow-auto max-h-40 font-mono">
                    {formatJson(event.request.body)}
                  </pre>
                </div>
              )}
            </div>
          </div>
          <div>
            <h4 className="text-xs font-semibold text-gray-500 uppercase mb-2">Response</h4>
            {event.response ? (
              <div className="text-xs space-y-1">
                <div><span className="text-gray-500">Status:</span> {event.response.status}</div>
                {Object.entries(event.response.headers).map(([k, v]) => (
                  <div key={k}><span className="text-gray-500">{k}:</span> {v}</div>
                ))}
                {event.response.body && (
                  <div className="mt-2">
                    <span className="text-gray-500">Body:</span>
                    <pre className="mt-1 p-2 bg-white rounded border text-xs overflow-auto max-h-40 font-mono">
                      {formatJson(event.response.body)}
                    </pre>
                  </div>
                )}
              </div>
            ) : (
              <div className="text-xs text-red-500">No matching stub found</div>
            )}
            {event.matchResult && !event.wasMatched && (
              <div className="mt-3">
                <span className="text-xs text-gray-500">Match explanation:</span>
                <div className="text-xs text-red-600 mt-1">{event.matchResult.explanation || 'No match'}</div>
              </div>
            )}
          </div>
        </div>
      )}
    </div>
  )
}

function formatJson(str: string): string {
  try {
    return JSON.stringify(JSON.parse(str), null, 2)
  } catch {
    return str
  }
}
