import { useEffect, useState } from 'react'
import { RefreshCw, Trash2 } from 'lucide-react'
import * as api from '../../api/client'
import type { VersionInfo } from '../../api/types'
import { toast } from 'sonner'

export default function SettingsPanel() {
  const [version, setVersion] = useState<VersionInfo | null>(null)
  const [stubCount, setStubCount] = useState(0)
  const [journalCount, setJournalCount] = useState(0)

  useEffect(() => {
    loadInfo()
  }, [])

  async function loadInfo() {
    try {
      const [ver, stubs, journal] = await Promise.all([
        api.getVersion(),
        api.listStubs(),
        api.getJournalCount(),
      ])
      setVersion(ver)
      setStubCount(stubs.total)
      setJournalCount(journal.count)
    } catch {
      // Server might be offline
    }
  }

  async function handleResetAll() {
    if (confirm('This will delete ALL stubs, journal entries, and reset all scenarios. Continue?')) {
      try {
        await api.resetAll()
        toast.success('All state reset')
        loadInfo()
      } catch (e) {
        toast.error((e as Error).message)
      }
    }
  }

  return (
    <div className="p-6 max-w-2xl">
      <h1 className="text-2xl font-bold mb-6">Settings</h1>

      {/* Server info */}
      <Section title="Server Information">
        <InfoRow label="Name" value={version?.name || '-'} />
        <InfoRow label="Version" value={version?.version || '-'} />
        <InfoRow label="Active Stubs" value={stubCount.toString()} />
        <InfoRow label="Journal Entries" value={journalCount.toString()} />
      </Section>

      {/* Danger zone */}
      <Section title="Danger Zone" danger>
        <div className="flex items-center justify-between">
          <div>
            <p className="font-medium text-sm">Reset all state</p>
            <p className="text-xs text-gray-500">Delete all stubs, clear journal, reset scenarios</p>
          </div>
          <button
            onClick={handleResetAll}
            className="flex items-center gap-1 px-3 py-2 bg-red-600 text-white rounded-lg text-sm hover:bg-red-700"
          >
            <Trash2 className="w-4 h-4" /> Reset All
          </button>
        </div>
      </Section>

      {/* About */}
      <Section title="About">
        <p className="text-sm text-gray-600">
          MockPilot is a fast, feature-rich API mock server with a web UI, multi-protocol support,
          and contract testing built-in. Built with Rust and React.
        </p>
        <div className="mt-3 flex gap-4 text-xs text-blue-600">
          <a href="https://github.com/mockpilot/mockpilot" target="_blank" rel="noopener noreferrer">GitHub</a>
          <a href="https://mockpilot.dev/docs" target="_blank" rel="noopener noreferrer">Documentation</a>
        </div>
      </Section>
    </div>
  )
}

function Section({ title, children, danger }: { title: string; children: React.ReactNode; danger?: boolean }) {
  return (
    <div className={`mb-6 bg-white rounded-lg shadow ${danger ? 'border border-red-200' : ''}`}>
      <div className={`px-4 py-3 border-b ${danger ? 'bg-red-50' : 'bg-gray-50'}`}>
        <h2 className={`font-semibold text-sm ${danger ? 'text-red-700' : ''}`}>{title}</h2>
      </div>
      <div className="p-4">{children}</div>
    </div>
  )
}

function InfoRow({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex items-center justify-between py-2 border-b last:border-0">
      <span className="text-sm text-gray-500">{label}</span>
      <span className="text-sm font-medium">{value}</span>
    </div>
  )
}
