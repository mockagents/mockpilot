import { useEffect, useState } from 'react'
import { Plus, Trash2, Search, Edit } from 'lucide-react'
import { useStubStore } from '../../stores/stubStore'
import type { StubMapping } from '../../api/types'
import StubEditor from './StubEditor'

export default function StubList() {
  const { stubs, loading, fetchStubs, deleteStub, searchQuery, setSearchQuery, methodFilter, setMethodFilter } = useStubStore()
  const [selectedStub, setSelectedStub] = useState<StubMapping | null>(null)
  const [showEditor, setShowEditor] = useState(false)
  const [selectedIds, setSelectedIds] = useState<Set<string>>(new Set())

  useEffect(() => { fetchStubs() }, [])

  const filtered = stubs.filter((s) => {
    const matchesSearch = searchQuery === '' ||
      s.name?.toLowerCase().includes(searchQuery.toLowerCase()) ||
      JSON.stringify(s.request.url).toLowerCase().includes(searchQuery.toLowerCase())
    const matchesMethod = !methodFilter || s.request.method === methodFilter
    return matchesSearch && matchesMethod
  })

  const methods = ['GET', 'POST', 'PUT', 'DELETE', 'PATCH']

  function getUrlDisplay(stub: StubMapping): string {
    const url = stub.request.url
    if ('value' in url) return url.value
    return '*'
  }

  return (
    <div className="p-6">
      <div className="flex items-center justify-between mb-6">
        <h1 className="text-2xl font-bold">Stubs</h1>
        <button
          onClick={() => { setSelectedStub(null); setShowEditor(true) }}
          className="flex items-center gap-2 px-4 py-2 bg-blue-600 text-white rounded-lg hover:bg-blue-700 text-sm"
        >
          <Plus className="w-4 h-4" /> New Stub
        </button>
      </div>

      {/* Filters */}
      <div className="flex gap-3 mb-4">
        <div className="relative flex-1 max-w-md">
          <Search className="absolute left-3 top-2.5 w-4 h-4 text-gray-400" />
          <input
            type="text"
            placeholder="Search stubs..."
            value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
            className="w-full pl-10 pr-4 py-2 border rounded-lg text-sm focus:outline-none focus:ring-2 focus:ring-blue-500"
          />
        </div>
        <div className="flex gap-1">
          <button
            onClick={() => setMethodFilter(null)}
            className={`px-3 py-1.5 text-xs rounded-lg ${!methodFilter ? 'bg-gray-900 text-white' : 'bg-gray-100 text-gray-600 hover:bg-gray-200'}`}
          >
            All
          </button>
          {methods.map((m) => (
            <button
              key={m}
              onClick={() => setMethodFilter(methodFilter === m ? null : m)}
              className={`px-3 py-1.5 text-xs rounded-lg font-mono ${methodFilter === m ? 'bg-gray-900 text-white' : 'bg-gray-100 text-gray-600 hover:bg-gray-200'}`}
            >
              {m}
            </button>
          ))}
        </div>
      </div>

      {/* Stub table */}
      <div className="bg-white rounded-lg shadow">
        {loading ? (
          <div className="p-8 text-center text-gray-400">Loading...</div>
        ) : filtered.length === 0 ? (
          <div className="p-8 text-center text-gray-400">
            {stubs.length === 0 ? 'No stubs configured. Create one to get started.' : 'No stubs match your filters.'}
          </div>
        ) : (
          <table className="w-full text-sm">
            <thead className="bg-gray-50 text-left text-xs text-gray-500 uppercase">
              <tr>
                <th className="px-4 py-2 w-8">
                  <input
                    type="checkbox"
                    checked={selectedIds.size === filtered.length && filtered.length > 0}
                    onChange={(e) => setSelectedIds(e.target.checked ? new Set(filtered.map(s => s.id)) : new Set())}
                  />
                </th>
                <th className="px-4 py-2">Method</th>
                <th className="px-4 py-2">URL</th>
                <th className="px-4 py-2">Name</th>
                <th className="px-4 py-2">Status</th>
                <th className="px-4 py-2">Hits</th>
                <th className="px-4 py-2">Priority</th>
                <th className="px-4 py-2 w-20">Actions</th>
              </tr>
            </thead>
            <tbody>
              {filtered.map((stub) => (
                <tr key={stub.id} className="border-t hover:bg-gray-50">
                  <td className="px-4 py-2">
                    <input
                      type="checkbox"
                      checked={selectedIds.has(stub.id)}
                      onChange={(e) => {
                        const next = new Set(selectedIds)
                        e.target.checked ? next.add(stub.id) : next.delete(stub.id)
                        setSelectedIds(next)
                      }}
                    />
                  </td>
                  <td className="px-4 py-2">
                    <span className="font-mono text-xs font-medium px-1.5 py-0.5 rounded bg-gray-100">
                      {stub.request.method || 'ANY'}
                    </span>
                  </td>
                  <td className="px-4 py-2 font-mono text-xs max-w-xs truncate">{getUrlDisplay(stub)}</td>
                  <td className="px-4 py-2 text-gray-600 truncate max-w-xs">{stub.name || '-'}</td>
                  <td className="px-4 py-2">
                    <span className={`text-xs font-medium ${stub.response.status < 300 ? 'text-green-600' : stub.response.status < 400 ? 'text-yellow-600' : 'text-red-600'}`}>
                      {stub.response.status}
                    </span>
                  </td>
                  <td className="px-4 py-2 text-gray-500">{stub.hitCount}</td>
                  <td className="px-4 py-2 text-gray-500">{stub.priority}</td>
                  <td className="px-4 py-2">
                    <div className="flex gap-1">
                      <button
                        onClick={() => { setSelectedStub(stub); setShowEditor(true) }}
                        className="p-1 text-gray-400 hover:text-blue-600"
                        title="Edit"
                      >
                        <Edit className="w-4 h-4" />
                      </button>
                      <button
                        onClick={() => { if (confirm('Delete this stub?')) deleteStub(stub.id) }}
                        className="p-1 text-gray-400 hover:text-red-600"
                        title="Delete"
                      >
                        <Trash2 className="w-4 h-4" />
                      </button>
                    </div>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </div>

      {/* Bulk actions */}
      {selectedIds.size > 0 && (
        <div className="fixed bottom-6 left-1/2 -translate-x-1/2 bg-gray-900 text-white px-6 py-3 rounded-lg shadow-lg flex items-center gap-4">
          <span className="text-sm">{selectedIds.size} selected</span>
          <button
            onClick={async () => {
              if (confirm(`Delete ${selectedIds.size} stubs?`)) {
                await useStubStore.getState().batchDelete(Array.from(selectedIds))
                setSelectedIds(new Set())
              }
            }}
            className="flex items-center gap-1 px-3 py-1 bg-red-600 rounded text-sm hover:bg-red-700"
          >
            <Trash2 className="w-3 h-3" /> Delete
          </button>
        </div>
      )}

      {/* Editor modal */}
      {showEditor && (
        <StubEditor
          stub={selectedStub}
          onClose={() => setShowEditor(false)}
          onSaved={() => { setShowEditor(false); fetchStubs() }}
        />
      )}
    </div>
  )
}
