import { useEffect, useState } from 'react'
import { Link } from 'react-router-dom'
import { ArrowUpRight, Pencil, Trash2, Webhook } from 'lucide-react'
import { listScenarios } from '../../api/client'
import type { ScenarioRef, StubMapping, UrlPattern } from '../../api/types'
import { isCallbackPath, redact, sensitive } from '../../monitor/model'
import { Dialog, Method, Status } from '../common'

const urlLabels: Record<UrlPattern['type'], string> = {
  Url: 'Exact URL',
  UrlPath: 'Exact path',
  UrlPathTemplate: 'Path template',
  UrlRegex: 'URL regex',
  UrlPathRegex: 'Path regex',
  Any: 'Any URL',
}

export function endpoint(stub: StubMapping) {
  const url = stub.request.url
  if (url.type === 'Any') return '*'
  if (url.type !== 'Url') return url.value
  return url.value.replace(/([?&])([^=&#]+)=([^&#]*)/g, (match, separator, key) =>
    sensitive.test(key) ? `${separator}${key}=••••••` : match)
}

export function callbackStub(stub: StubMapping) {
  return stub.metadata.callback === true || isCallbackPath(endpoint(stub))
}

function Code({ value }: { value: unknown }) {
  return (
    <pre className="max-h-64 overflow-auto whitespace-pre-wrap break-all rounded-lg border border-gray-200 bg-gray-50 p-3 font-mono text-xs leading-5">
      {typeof value === 'string' ? value : JSON.stringify(redact(value), null, 2)}
    </pre>
  )
}

function ScenarioState({ scenario }: { scenario: ScenarioRef }) {
  const [state, setState] = useState<string>()
  const [failed, setFailed] = useState(false)
  useEffect(() => {
    let cancelled = false
    listScenarios().then(({ scenarios }) => {
      if (cancelled) return
      // A missing scenario starts in Started when the server first checks it.
      setState(scenarios.find(s => s.name === scenario.name)?.currentState ?? 'Started')
    }).catch(() => { if (!cancelled) setFailed(true) })
    return () => { cancelled = true }
  }, [scenario.name])

  return (
    <section className="space-y-2 border-t pt-4">
      <h3 className="font-semibold">Scenario · {scenario.name}</h3>
      <p className="text-gray-600">Requires {scenario.requiredState || 'any state'}{scenario.newState && ` · Transitions to ${scenario.newState}`}</p>
      {failed ? <p role="alert">Could not load the current scenario state.</p>
        : state === undefined ? <p>Checking current state…</p>
        : scenario.requiredState && state !== scenario.requiredState
          ? <p className="text-amber-800">Current state “{state}” does not meet the required state.</p>
          : <p className="text-emerald-700">Current state “{state}” allows this rule.</p>}
    </section>
  )
}

interface Props {
  stub: StubMapping
  onClose: () => void
  onEdit: () => void
  onDelete: () => void
}

export default function StubDetails({ stub, onClose, onEdit, onDelete }: Props) {
  const { request, response, scenario } = stub
  const { delay, body } = response
  const rules = Object.fromEntries(Object.entries(request).filter(([name, value]) =>
    name !== 'method' && name !== 'url' && value && Object.keys(value).length > 0,
  ))
  const details = [
    ['Priority', stub.priority],
    ['Lifetime hits', stub.hitCount.toLocaleString()],
    ['Last hit', stub.lastHitAt ? new Date(stub.lastHitAt).toLocaleString() : 'Never'],
    ['Updated', new Date(stub.updatedAt).toLocaleString()],
  ]

  return (
    <Dialog title="Stub details" onClose={onClose} drawer>
      <div className="space-y-5 break-words text-sm">
        <div className="space-y-2">
          {stub.name && <h3 className="text-lg font-semibold">{stub.name}</h3>}
          <div className="flex items-start gap-2">
            <Method method={request.method || 'ANY'} />
            <code className="min-w-0 break-all">{endpoint(stub)}</code>
          </div>
          {callbackStub(stub) &&
            <div className="flex items-center gap-1.5 text-xs font-medium text-indigo-700"><Webhook size={14} /> Incoming callback</div>}
          <p className="break-all font-mono text-xs text-gray-500">ID {stub.id}</p>
        </div>
        <div className="flex flex-wrap gap-2">
          <Link className="btn primary" to={`/journal?stub=${stub.id}`}>View requests <ArrowUpRight size={15} /></Link>
          <button className="btn" onClick={onEdit}><Pencil size={15} /> Edit</button>
          <button className="btn danger" onClick={onDelete}><Trash2 size={15} /> Delete</button>
        </div>
        <dl className="grid grid-cols-2 gap-4 rounded-xl border border-gray-200 p-4">
          {details.map(([label, value]) => (
            <div key={label}>
              <dt className="mb-1 text-xs text-gray-600">{label}</dt>
              <dd className="font-medium">{value}</dd>
            </div>
          ))}
        </dl>
        {scenario && <ScenarioState key={scenario.name} scenario={scenario} />}
        <section className="space-y-2 border-t pt-4">
          <div className="flex items-center gap-2">
            <h3 className="font-semibold">Configured response</h3>
            <Status status={response.status} />
          </div>
          {delay?.type === 'Fixed' && <p>Fixed delay of {delay.milliseconds} ms</p>}
          {delay?.type === 'Uniform' && <p>Uniform delay of {delay.lower}–{delay.upper} ms</p>}
          {Object.keys(response.headers).length > 0 && <>
            <p className="text-xs text-gray-600">Headers</p>
            <Code value={response.headers} />
          </>}
          <p className="text-xs text-gray-600">{body ? `Body · ${body.type}` : 'No response body'}</p>
          {body && <Code value={body.value} />}
        </section>
        <section className="space-y-2 border-t pt-4">
          <h3 className="font-semibold">Request rules</h3>
          <p className="text-gray-600">{urlLabels[request.url.type]} · Lower priority numbers match first.</p>
          {Object.keys(rules).length > 0 ? <Code value={rules} /> : <p className="text-gray-600">No additional request conditions.</p>}
        </section>
        {Object.keys(stub.metadata).length > 0 && (
          <section className="space-y-2 border-t pt-4">
            <h3 className="font-semibold">Metadata</h3>
            <Code value={stub.metadata} />
          </section>
        )}
      </div>
    </Dialog>
  )
}
