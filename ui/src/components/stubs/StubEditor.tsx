import { useState, type FormEvent } from 'react'
import { Braces, ListFilter } from 'lucide-react'
import { toast } from 'sonner'
import type { RequestPattern, ResponseBody, ResponseDefinition, StubMapping, UrlPattern } from '../../api/types'
import { createStub, updateStub } from '../../api/client'
import { isCallbackPath, pathOf } from '../../monitor/model'
import { Dialog } from '../common'

export const methods = ['GET', 'POST', 'PUT', 'PATCH', 'DELETE', 'HEAD', 'OPTIONS', 'TRACE', 'ANY']

interface Props {
  stub: StubMapping | null
  callback: boolean
  method: string | null
  path: string | null
  onClose: () => void
  onSaved: () => void
}

type Draft = Omit<Partial<StubMapping>, 'request' | 'response'> & {
  request: Partial<RequestPattern> & { url: UrlPattern }
  response: Partial<ResponseDefinition>
}

function initialDraft({ stub, callback, method, path }: Props): Draft {
  if (stub) {
    // Editing always targets the original ID. Server-owned counters and times
    // must not become stale writes when another request hits this stub.
    const { name, priority, request, response, scenario, metadata, persistent, insertionIndex } = stub
    return { name, priority, request, response, scenario, metadata, persistent, insertionIndex }
  }
  const value = path ? pathOf(path) : callback ? '/callbacks/payment' : '/api/example'
  return {
    request: {
      method: method && methods.includes(method) ? method : callback ? 'POST' : 'GET',
      url: { type: 'UrlPath', value },
    },
    response: { status: 200, body: { type: 'Json', value: { ok: true } } },
    metadata: callback || isCallbackPath(value) ? { callback: true } : {},
  }
}

function parseDraft(source: string): Draft {
  const data = JSON.parse(source)
  if (!data?.request?.url?.type || !data.response || typeof data.response !== 'object' || Array.isArray(data.response)) {
    throw new Error('Provide a request with a URL pattern and a response object.')
  }
  if (['queryParams', 'bodyPatterns', 'pathParams'].some(key => key in data.request)) {
    throw new Error('Use query_params, body_patterns and path_params for native request rules.')
  }
  if (data.request.method && !methods.includes(data.request.method)) {
    throw new Error('Use an uppercase HTTP method such as GET or POST.')
  }
  if (data.response.body && !['Json', 'Literal', 'Template', 'Base64', 'File'].includes(data.response.body.type)) {
    throw new Error('Provide a response body with a type and value, e.g. {"type":"Json","value":{"ok":true}}.')
  }
  if (data.id) throw new Error('Remove id. MockPilot assigns the stub ID automatically.')
  return data
}

function readFields(draft: Draft, form: FormData): Draft {
  const field = (key: string) => String(form.get(key) ?? '')
  const type = field('bodyType') as ResponseBody['type']
  const text = field('body')
  let body: ResponseBody | undefined
  if (type === 'Json') {
    try { body = { type, value: JSON.parse(text) } }
    catch { throw new Error('Enter a valid JSON response body or select Text.') }
  } else if (type) body = { type, value: text }

  const metadata = { ...draft.metadata }
  if (form.has('callback')) metadata.callback = true
  else if (metadata.callback === true) delete metadata.callback

  const urlType = field('urlType') as UrlPattern['type']
  const url: UrlPattern = urlType === 'Any' ? { type: 'Any' } : { type: urlType, value: field('url') }
  return {
    ...draft,
    name: field('name').trim() || undefined,
    priority: Number(field('priority')),
    request: { ...draft.request, method: field('method'), url },
    response: {
      ...draft.response,
      status: Number(field('status')),
      headers: draft.response.headers ?? (type === 'Json' ? { 'Content-Type': ['application/json'] } : undefined),
      body,
    },
    metadata,
  }
}

function Fields({ draft }: { draft: Draft }) {
  const { request, response } = draft
  const [urlType, setUrlType] = useState<string>(request.url.type)
  const [bodyType, setBodyType] = useState<string>(response.body?.type ?? '')
  const bodyText = response.body?.type === 'Json'
    ? JSON.stringify(response.body.value, null, 2) : response.body?.value

  return (
    <div className="grid grid-cols-2 gap-4 text-sm [&_label]:grid [&_label]:gap-1.5 [&_label]:font-medium">
      <label className="col-span-2">Stub name
        <input name="name" className="field w-full" placeholder="Optional name" defaultValue={draft.name} />
      </label>
      <label>Method
        <select name="method" className="field w-full" defaultValue={request.method || 'ANY'}>
          {methods.map(m => <option key={m}>{m}</option>)}
        </select>
      </label>
      <label>Match by
        <select name="urlType" className="field w-full" value={urlType} onChange={e => setUrlType(e.target.value)}>
          <option value="UrlPath">Exact path</option>
          <option value="Url">Exact URL</option>
          <option value="UrlPathTemplate">Path template</option>
          <option value="UrlPathRegex">Path regex</option>
          <option value="UrlRegex">URL regex</option>
          <option value="Any">Any URL</option>
        </select>
      </label>
      <label className={`col-span-2 ${urlType === 'Any' ? '!hidden' : ''}`}>Endpoint
        <input name="url" required={urlType !== 'Any'} className="field w-full font-mono"
          defaultValue={request.url.type === 'Any' ? '/' : request.url.value} placeholder="/api/orders" />
      </label>
      <label>Priority
        <input name="priority" className="field w-full" type="number" required defaultValue={draft.priority ?? 5} />
      </label>
      <label>Response status
        <input name="status" className="field w-full" type="number" min="100" max="999" required defaultValue={response.status ?? 200} />
      </label>
      <div className="col-span-2 grid gap-1.5">
        <label htmlFor="stub-body-type">Response body</label>
        <select id="stub-body-type" name="bodyType" className="field w-full" value={bodyType} onChange={e => setBodyType(e.target.value)}>
          <option value="Json">JSON</option>
          <option value="Literal">Text</option>
          <option value="Template">Template</option>
          <option value="Base64">Base64</option>
          {bodyType === 'File' && <option value="File">File</option>}
          <option value="">No body</option>
        </select>
        <textarea name="body" rows={4} hidden={!bodyType} aria-label="Response content" spellCheck={false}
          className="w-full rounded-lg border border-gray-300 p-3 font-mono text-xs leading-5"
          defaultValue={bodyText} />
      </div>
      <label className="col-span-2 !flex items-center">
        <input name="callback" type="checkbox" className="size-4 accent-indigo-600" defaultChecked={draft.metadata?.callback === true} />
        Tag as an incoming callback
      </label>
    </div>
  )
}

export default function StubEditor(props: Props) {
  const { stub, callback, onClose, onSaved } = props
  const [draft, setDraft] = useState(() => initialDraft(props))
  const [source, setSource] = useState<string | null>(null)
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState<string | null>(null)

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    setError(null)
    try {
      const next = source === null ? readFields(draft, new FormData(event.currentTarget)) : parseDraft(source)
      if ((event.nativeEvent as SubmitEvent).submitter?.getAttribute('value') === 'switch') {
        setDraft(next)
        setSource(source === null ? JSON.stringify(next, null, 2) : null)
        return
      }
      setSaving(true)
      // The native create/update endpoints fill omitted request and response defaults.
      if (stub) await updateStub(stub.id, next as Partial<StubMapping>)
      else await createStub(next as Partial<StubMapping>)
      toast.success(stub ? 'Stub updated' : 'Stub created')
      onSaved()
    } catch (e) {
      setError((e as Error).message)
    } finally {
      setSaving(false)
    }
  }

  return (
    <Dialog title={stub ? 'Edit stub' : callback ? 'New callback stub' : 'New Stub'} onClose={() => { if (!saving) onClose() }}>
      <form className="space-y-4" onSubmit={submit}>
        {source === null ? <Fields draft={draft} /> : (
          <label className="block text-sm font-medium">Native stub definition
            <textarea className="mt-2 block h-[44vh] w-full resize-y rounded-lg border border-gray-300 p-3 font-mono text-xs leading-5"
              value={source} onChange={e => setSource(e.target.value)} spellCheck={false} />
          </label>
        )}
        <p className="text-xs text-gray-600">Use JSON to configure headers, request matchers, delays and scenario rules.</p>
        {error && <p role="alert" className="break-words rounded-lg bg-red-50 p-3 text-sm text-red-800">{error}</p>}
        <div className="flex flex-wrap items-center justify-end gap-2 border-t pt-4">
          <button className="btn" type="button" disabled={saving} onClick={onClose}>Cancel</button>
          <button className="btn primary" disabled={saving} type="submit">{saving ? 'Saving…' : stub ? 'Save changes' : 'Create stub'}</button>
          <button className="btn order-first mr-auto" value="switch" type="submit" disabled={saving}>
            {source === null ? <><Braces size={16} /> Edit JSON</> : <><ListFilter size={16} /> Form</>}
          </button>
        </div>
      </form>
    </Dialog>
  )
}
