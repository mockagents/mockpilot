import { useEffect, useRef, useState } from 'react'
import { Outlet, Link, NavLink, useLocation, useSearchParams } from 'react-router-dom'
import { LayoutDashboard, Layers, ScrollText, Upload, Settings, Webhook, ChartNoAxesCombined,
  CircleAlert, PanelLeft, Search, RefreshCw, BookOpen, X, ArrowUpRight, Menu } from 'lucide-react'
import { useMonitor } from '../../monitor/Monitor'
import { isError, matchesQuery, number, pathOf, stubLabel, timeLabel } from '../../monitor/model'
import Inspector from '../journal/Inspector'
import AdminConnection from './AdminConnection'
import { Dialog, Method, Status } from '../common'

const items = [
  { to: '/', icon: LayoutDashboard, label: 'Dashboard' },
  { to: '/stubs', icon: Layers, label: 'Stubs' },
  { to: '/journal', icon: ScrollText, label: 'Request journal' },
  { to: '/callbacks', icon: Webhook, label: 'Callbacks' },
  { to: '/errors', icon: CircleAlert, label: 'Errors' },
  { to: '/reports', icon: ChartNoAxesCombined, label: 'Reports' },
  { to: '/import', icon: Upload, label: 'Import OpenAPI' },
  { to: '/settings', icon: Settings, label: 'Settings' },
]

function SearchDialog({ close }: { close: () => void }) {
  const { filtered, stubs, byId } = useMonitor()
  const [q, setQ] = useState('')
  const term = q.trim().toLowerCase()
  const found = stubs.filter(s => [s.name, s.id, s.request.method, stubLabel(s), 'value' in s.request.url && pathOf(s.request.url.value)]
    .join(' ').toLowerCase().includes(term)).slice(0, 4)
  const events = filtered.filter(e => matchesQuery(e, byId.get(e.stubId || ''), term)).slice(0, 5)
  return <Dialog title="Search MockPilot" onClose={close}>
    <input autoFocus type="search" className="field w-full" aria-label="Search requests and stubs"
      placeholder="Search paths, names, IDs or statuses" value={q} onChange={e => setQ(e.target.value)} />
    <div className="results">
      <h3>Registered HTTP stubs</h3>
      {found.map(s => <Link key={s.id} to={`/stubs?stub=${s.id}`} onClick={close}><Method method={s.request.method || 'ANY'} />
        <span className="truncate">{stubLabel(s)}</span><Status status={s.response.status} /></Link>)}
      {!found.length && <p className="muted">No matching stubs</p>}
      <h3>Requests in the selected period</h3>
      {events.map(e => <Link key={e.id} to={`/journal?event=${e.id}`} onClick={close}><Method method={e.request.method} />
        <code className="truncate">{pathOf(e.request.url)}</code><Status status={e.response?.status} /></Link>)}
      {!events.length && <p className="muted">No matching requests</p>}
    </div>
  </Dialog>
}

export default function Layout() {
  const { pathname } = useLocation()
  const [params, setParams] = useSearchParams()
  const eventId = params.get('event')
  const { filtered, stubs, error, loading, refreshing, refresh, paused, setPaused, updated, total, events, version } = useMonitor()
  const [collapsed, setCollapsed] = useState(false)
  const [mobile, setMobile] = useState(false)
  const [search, setSearch] = useState(false)
  const nav = useRef<HTMLElement>(null)
  const menu = useRef<HTMLButtonElement>(null)
  const errors = filtered.filter(isError).length

  useEffect(() => { setMobile(false); window.scrollTo(0, 0) }, [pathname])
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && mobile) { setMobile(false); menu.current?.focus() }
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'k' && !document.querySelector('dialog[open]')) {
        e.preventDefault()
        setSearch(true)
      }
    }
    document.addEventListener('keydown', key)
    return () => document.removeEventListener('keydown', key)
  }, [mobile])
  useEffect(() => {
    if (!mobile) return
    nav.current?.querySelector('button')?.focus()
    const desktop = window.matchMedia('(min-width: 901px)')
    const close = () => { if (desktop.matches) setMobile(false) }
    desktop.addEventListener('change', close)
    return () => desktop.removeEventListener('change', close)
  }, [mobile])

  return <div className={`shell ${collapsed ? 'compact' : ''} ${mobile ? 'menu-open' : ''}`}>
    <a href="#content" className="skip">Skip to content</a>
    {mobile && <button className="backdrop" tabIndex={-1} aria-label="Close menu" onClick={() => setMobile(false)} />}
    <aside ref={nav} className="sidebar">
      <div className="brand">
        <Link to="/" aria-label="MockPilot" onClick={() => setMobile(false)}><img className="brand-mark" alt="" src={import.meta.env.BASE_URL + 'mockpilot-mark.svg'} /><span>MockPilot</span></Link>
        <button className="icon-btn mobile" aria-label="Close navigation" onClick={() => setMobile(false)}><X size={20} /></button>
      </div>
      <nav aria-label="Main">
        {items.map(({ to, label, icon: Icon }, index) => <div key={to}>
          {(index === 0 || index === 6) && <div className="nav-label">{index === 0 ? 'Workspace' : 'Tools'}</div>}
          <NavLink to={to} end={to === '/'} title={label} aria-label={label} onClick={() => setMobile(false)}>
            <Icon size={18} /><span>{label}</span>
            {!!stubs.length && to === '/stubs' && <small>{number(stubs.length)}</small>}
            {!!errors && to === '/errors' && <small className="error-count">{number(errors)}</small>}
          </NavLink>
        </div>)}
      </nav>
      <div className="side-footer">
        <a href="https://github.com/mockagents/mockpilot#readme" target="_blank" rel="noreferrer" title="Documentation" aria-label="Documentation">
          <BookOpen size={17} /><span>Documentation</span><ArrowUpRight size={14} />
        </a>
        {version && <div>MockPilot v{version}</div>}
      </div>
    </aside>
    <div className="workspace" inert={mobile}>
      <header className="topbar">
        <button className="icon-btn desktop" aria-label={collapsed ? 'Expand navigation' : 'Collapse navigation'} onClick={() => setCollapsed(!collapsed)}><PanelLeft size={18} /></button>
        <button ref={menu} className="icon-btn mobile" aria-label="Open navigation" aria-expanded={mobile} onClick={() => setMobile(true)}><Menu size={20} /></button>
        <span className="divider" />
        <AdminConnection />
        <div className="grow" />
        <button className="search-btn" onClick={() => setSearch(true)} aria-label="Search requests and stubs">
          <Search size={15} /><span>Search…</span><kbd>⌘ K</kbd>
        </button>
        <span className="divider" />
        <button className="live" data-state={error ? 'offline' : loading || paused ? 'paused' : 'online'}
          onClick={() => setPaused(!paused)} disabled={!!error || loading}
          title={`${paused ? 'Resume' : 'Pause'} updates · Last refreshed ${updated ? timeLabel(updated, true) : '—'}`}>
          <i />{error ? 'Offline' : loading ? 'Connecting' : paused ? 'Paused' : 'Live'}
        </button>
        <button className="icon-btn" onClick={() => void refresh()} aria-label="Refresh data" disabled={refreshing}>
          <RefreshCw size={16} className={refreshing ? 'animate-spin' : ''} />
        </button>
      </header>
      <main id="content" tabIndex={-1}>
        {error && <div className="notice warning" role="alert">{error} {updated ? `Showing data from ${timeLabel(updated, true)}.` : ''} <button onClick={() => void refresh()}>Retry</button></div>}
        {total > events.length && <div className="notice">Showing the latest {number(events.length)} of {number(total)} journal entries. Filters and reports apply to this selection.</div>}
        <Outlet />
      </main>
    </div>
    {eventId && <Inspector key={eventId} id={eventId} onClose={() => {
      const next = new URLSearchParams(params)
      next.delete('event')
      setParams(next, { replace: true })
    }} />}
    {search && <SearchDialog close={() => setSearch(false)} />}
  </div>
}
