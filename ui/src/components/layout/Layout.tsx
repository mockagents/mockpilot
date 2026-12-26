import { Outlet, NavLink } from 'react-router-dom'
import { LayoutDashboard, FileJson, ScrollText, Upload, Settings, Zap } from 'lucide-react'
import AdminConnection from './AdminConnection'

const navItems = [
  { to: '/', icon: LayoutDashboard, label: 'Dashboard' },
  { to: '/stubs', icon: FileJson, label: 'Stubs' },
  { to: '/journal', icon: ScrollText, label: 'Journal' },
  { to: '/import', icon: Upload, label: 'Import' },
  { to: '/settings', icon: Settings, label: 'Settings' },
]

export default function Layout() {
  return (
    <div className="flex h-screen">
      {/* Sidebar */}
      <aside className="w-56 bg-gray-900 text-white flex flex-col">
        <div className="p-4 border-b border-gray-700 flex items-center gap-2">
          <Zap className="w-6 h-6 text-blue-400" />
          <h1 className="text-lg font-bold">MockPilot</h1>
        </div>
        <nav className="flex-1 p-2">
          {navItems.map(({ to, icon: Icon, label }) => (
            <NavLink
              key={to}
              to={to}
              end={to === '/'}
              className={({ isActive }) =>
                `flex items-center gap-3 px-3 py-2 rounded-lg mb-1 text-sm transition-colors ${
                  isActive
                    ? 'bg-blue-600 text-white'
                    : 'text-gray-300 hover:bg-gray-800 hover:text-white'
                }`
              }
            >
              <Icon className="w-4 h-4" />
              {label}
            </NavLink>
          ))}
        </nav>
        <AdminConnection />
        <div className="p-3 border-t border-gray-700 text-xs text-gray-500">
          MockPilot v0.1.0
        </div>
      </aside>

      {/* Main content */}
      <main className="flex-1 overflow-auto bg-gray-50">
        <Outlet />
      </main>
    </div>
  )
}
