import { useState } from 'react'
import { X } from 'lucide-react'
import type { StubMapping } from '../../api/types'
import * as api from '../../api/client'
import { toast } from 'sonner'

interface Props {
  stub: StubMapping | null
  onClose: () => void
  onSaved: () => void
}

const DEFAULT_STUB = `{
  "id": "00000000-0000-0000-0000-000000000000",
  "priority": 5,
  "request": {
    "method": "GET",
    "url": { "type": "UrlPath", "value": "/api/example" },
    "headers": {},
    "queryParams": {},
    "cookies": {},
    "bodyPatterns": [],
    "pathParams": {}
  },
  "response": {
    "status": 200,
    "headers": {
      "Content-Type": ["application/json"]
    },
    "body": {
      "type": "Json",
      "value": { "message": "Hello from MockPilot!" }
    },
    "transformers": []
  },
  "metadata": {},
  "persistent": true,
  "insertionIndex": 0,
  "hitCount": 0,
  "createdAt": "${new Date().toISOString()}",
  "updatedAt": "${new Date().toISOString()}"
}`

export default function StubEditor({ stub, onClose, onSaved }: Props) {
  const [json, setJson] = useState(
    stub ? JSON.stringify(stub, null, 2) : DEFAULT_STUB
  )
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState<string | null>(null)

  async function handleSave() {
    setSaving(true)
    setError(null)
    try {
      const parsed = JSON.parse(json) as StubMapping
      if (stub) {
        await api.updateStub(stub.id, parsed)
        toast.success('Stub updated')
      } else {
        await api.createStub(parsed)
        toast.success('Stub created')
      }
      onSaved()
    } catch (e) {
      const msg = (e as Error).message
      setError(msg.includes('JSON') ? `Invalid JSON: ${msg}` : msg)
    } finally {
      setSaving(false)
    }
  }

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50">
      <div className="bg-white rounded-lg shadow-xl w-full max-w-3xl max-h-[90vh] flex flex-col">
        <div className="flex items-center justify-between px-4 py-3 border-b">
          <h2 className="font-semibold">{stub ? 'Edit Stub' : 'Create Stub'}</h2>
          <button onClick={onClose} className="p-1 hover:bg-gray-100 rounded">
            <X className="w-4 h-4" />
          </button>
        </div>

        <div className="flex-1 overflow-auto p-4">
          {error && (
            <div className="bg-red-50 border border-red-200 text-red-700 px-3 py-2 rounded mb-3 text-sm">
              {error}
            </div>
          )}
          <textarea
            value={json}
            onChange={(e) => setJson(e.target.value)}
            className="w-full h-[60vh] font-mono text-sm p-3 border rounded-lg focus:outline-none focus:ring-2 focus:ring-blue-500 resize-none"
            spellCheck={false}
          />
        </div>

        <div className="flex items-center justify-end gap-3 px-4 py-3 border-t">
          <button
            onClick={onClose}
            className="px-4 py-2 text-sm text-gray-600 hover:bg-gray-100 rounded-lg"
          >
            Cancel
          </button>
          <button
            onClick={handleSave}
            disabled={saving}
            className="px-4 py-2 text-sm bg-blue-600 text-white rounded-lg hover:bg-blue-700 disabled:opacity-50"
          >
            {saving ? 'Saving...' : stub ? 'Update' : 'Create'}
          </button>
        </div>
      </div>
    </div>
  )
}
