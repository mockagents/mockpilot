import { Routes, Route, Navigate } from 'react-router-dom'
import { Toaster } from 'sonner'
import Layout from './components/layout/Layout'
import Dashboard from './components/dashboard/Dashboard'
import StubList from './components/stubs/StubList'
import JournalView from './components/journal/JournalView'
import OpenApiImport from './components/openapi/OpenApiImport'
import SettingsPanel from './components/settings/SettingsPanel'
import Reports from './components/reports/Reports'
import { MonitorProvider } from './monitor/Monitor'

export default function App() {
  return (
    <MonitorProvider>
      <Toaster position="top-right" richColors />
      <Routes>
        <Route element={<Layout />}>
          <Route path="/" element={<Dashboard />} />
          <Route path="/stubs" element={<StubList />} />
          <Route path="/journal" element={<JournalView view="journal" />} />
          <Route path="/callbacks" element={<JournalView view="callbacks" />} />
          <Route path="/errors" element={<JournalView view="errors" />} />
          <Route path="/reports" element={<Reports />} />
          <Route path="*" element={<Navigate to="/" replace />} />
          <Route path="/import" element={<OpenApiImport />} />
          <Route path="/settings" element={<SettingsPanel />} />
        </Route>
      </Routes>
    </MonitorProvider>
  )
}
