import { useMonitor } from '../../monitor/Monitor'
import { Link } from 'react-router-dom'
import { useState } from 'react'
import { Upload, FileJson, Check } from 'lucide-react'
import * as api from '../../api/client'
import type { StubMapping } from '../../api/types'
import { toast } from 'sonner'

export default function OpenApiImport() {
  const { refresh } = useMonitor()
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
      void refresh()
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
    <div className="max-w-4xl">
      <h1 className="mb-2">Import OpenAPI Spec</h1>
      <p className="text-sm text-gray-500 mb-6">
        Create HTTP stubs from an OpenAPI 3.0 document.
      </p>

      {/* Drop zone */}
      <div
        onDragOver={(e) => e.preventDefault()}
        onDrop={handleFileDrop}
        className="panel border-dashed p-8 text-center mb-5 hover:border-indigo-400 transition-colors"
      >
        <Upload className="w-8 h-8 text-gray-400 mx-auto mb-3" />
        <p className="text-sm text-gray-600 mb-2">Drop your OpenAPI file here</p>
        <p className="text-xs text-gray-400 mb-3">Supports JSON and YAML formats</p>
        <label className="btn focus-within:ring-2">
          <FileJson className="w-4 h-4" /> Browse files
          <input type="file" accept=".json,.yaml,.yml" onChange={handleFileSelect} className="sr-only" />
        </label>
      </div>

      {/* Spec editor */}
      <div className="mb-4">
        <label htmlFor="spec" className="block text-sm font-medium text-gray-700 mb-2">Or paste a specification</label>
        <textarea
          id="spec" value={spec}
          onChange={(e) => { setSpec(e.target.value); setResult(null) }}
          placeholder='{"openapi": "3.0.0", "info": {...}, "paths": {...}}'
          className="w-full h-64 font-mono text-sm p-3 border rounded-lg focus:outline-none focus:ring-2 focus:ring-indigo-500 resize-none"
          spellCheck={false}
        />
      </div>

      <button
        onClick={handleImport}
        disabled={importing || !spec.trim()}
        className="btn primary"
      >
        {importing ? 'Importing...' : 'Import stubs'}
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
              <Link key={stub.id} to={`/stubs?stub=${stub.id}`} className="flex items-center gap-3 text-sm break-all hover:underline">
                <span className="font-mono text-xs px-1.5 py-0.5 rounded bg-green-100">
                  {stub.request.method || 'ANY'}
                </span>
                <span className="font-mono text-xs">
                  {'value' in stub.request.url ? stub.request.url.value : '*'}
                </span>
                <span className="text-gray-500">-</span>
                <span className="text-gray-600">{stub.name || 'Unnamed'}</span>
              </Link>
            ))}
          </div>
        </div>
      )}
    </div>
  )
}
