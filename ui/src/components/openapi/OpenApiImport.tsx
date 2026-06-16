import { useState } from 'react'
import { Upload, FileJson, Check } from 'lucide-react'
import * as api from '../../api/client'
import type { StubMapping } from '../../api/types'
import { toast } from 'sonner'

export default function OpenApiImport() {
  const [spec, setSpec] = useState('')
  const [importing, setImporting] = useState(false)
  const [result, setResult] = useState<{ stubsCreated: number; stubs: StubMapping[] } | null>(null)

  async function handleImport() {
    if (!spec.trim()) {
      toast.error('Please paste an OpenAPI spec')
      return
    }
    setImporting(true)
    try {
      const res = await api.importOpenApi(spec)
      setResult(res)
      toast.success(`Imported ${res.stubsCreated} stubs from OpenAPI spec`)
    } catch (e) {
      toast.error((e as Error).message)
    } finally {
      setImporting(false)
    }
  }

  function handleFileDrop(e: React.DragEvent) {
    e.preventDefault()
    const file = e.dataTransfer.files[0]
    if (file) {
      const reader = new FileReader()
      reader.onload = (ev) => {
        setSpec(ev.target?.result as string)
        setResult(null)
      }
      reader.readAsText(file)
    }
  }

  function handleFileSelect(e: React.ChangeEvent<HTMLInputElement>) {
    const file = e.target.files?.[0]
    if (file) {
      const reader = new FileReader()
      reader.onload = (ev) => {
        setSpec(ev.target?.result as string)
        setResult(null)
      }
      reader.readAsText(file)
    }
  }

  return (
    <div className="p-6 max-w-4xl">
      <h1 className="text-2xl font-bold mb-2">Import OpenAPI Spec</h1>
      <p className="text-sm text-gray-500 mb-6">
        Import an OpenAPI 3.0/3.1 specification to auto-generate mock stubs with realistic fake data.
      </p>

      {/* Drop zone */}
      <div
        onDragOver={(e) => e.preventDefault()}
        onDrop={handleFileDrop}
        className="border-2 border-dashed rounded-lg p-8 text-center mb-4 hover:border-blue-400 transition-colors"
      >
        <Upload className="w-8 h-8 text-gray-400 mx-auto mb-3" />
        <p className="text-sm text-gray-600 mb-2">Drag & drop your OpenAPI spec file here</p>
        <p className="text-xs text-gray-400 mb-3">Supports JSON and YAML formats</p>
        <label className="inline-flex items-center gap-2 px-4 py-2 bg-gray-100 rounded-lg text-sm cursor-pointer hover:bg-gray-200">
          <FileJson className="w-4 h-4" /> Browse files
          <input type="file" accept=".json,.yaml,.yml" onChange={handleFileSelect} className="hidden" />
        </label>
      </div>

      {/* Spec editor */}
      <div className="mb-4">
        <label className="block text-sm font-medium text-gray-700 mb-1">Or paste spec content:</label>
        <textarea
          value={spec}
          onChange={(e) => { setSpec(e.target.value); setResult(null) }}
          placeholder='{"openapi": "3.0.0", "info": {...}, "paths": {...}}'
          className="w-full h-64 font-mono text-sm p-3 border rounded-lg focus:outline-none focus:ring-2 focus:ring-blue-500 resize-none"
          spellCheck={false}
        />
      </div>

      <button
        onClick={handleImport}
        disabled={importing || !spec.trim()}
        className="flex items-center gap-2 px-6 py-2.5 bg-blue-600 text-white rounded-lg hover:bg-blue-700 disabled:opacity-50 text-sm font-medium"
      >
        {importing ? 'Importing...' : 'Import & Generate Stubs'}
      </button>

      {/* Results */}
      {result && (
        <div className="mt-6 bg-green-50 border border-green-200 rounded-lg p-4">
          <div className="flex items-center gap-2 mb-3">
            <Check className="w-5 h-5 text-green-600" />
            <span className="font-medium text-green-800">
              {result.stubsCreated} stubs generated successfully
            </span>
          </div>
          <div className="space-y-2">
            {result.stubs.map((stub) => (
              <div key={stub.id} className="flex items-center gap-3 text-sm">
                <span className="font-mono text-xs px-1.5 py-0.5 rounded bg-green-100">
                  {stub.request.method || 'ANY'}
                </span>
                <span className="font-mono text-xs">
                  {'value' in stub.request.url ? stub.request.url.value : '*'}
                </span>
                <span className="text-gray-500">-</span>
                <span className="text-gray-600">{stub.name || 'Unnamed'}</span>
              </div>
            ))}
          </div>
        </div>
      )}
    </div>
  )
}
