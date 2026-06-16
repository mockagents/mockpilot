import { Routes, Route } from 'react-router-dom'
import { Toaster } from 'sonner'
import Layout from './components/layout/Layout'
import Dashboard from './components/dashboard/Dashboard'
import StubList from './components/stubs/StubList'
import JournalView from './components/journal/JournalView'
import OpenApiImport from './components/openapi/OpenApiImport'
import SettingsPanel from './components/settings/SettingsPanel'

export default function App() {
  return (
    <>
      <Toaster position="top-right" richColors />
      <Routes>
        <Route element={<Layout />}>
          <Route path="/" element={<Dashboard />} />
          <Route path="/stubs" element={<StubList />} />
          <Route path="/journal" element={<JournalView />} />
          <Route path="/import" element={<OpenApiImport />} />
          <Route path="/settings" element={<SettingsPanel />} />
        </Route>
      </Routes>
    </>
  )
}
