const KEY_STORAGE = 'mockpilot.adminApiKey'
export const AUTH_CHANGED = 'mockpilot:auth-changed'
export const AUTH_REQUIRED = 'mockpilot:auth-required'

// The key is tab-scoped. Never put it in a URL, event detail, or error message.
let memoryKey: string | undefined
export function getApiKey(): string {
  if (memoryKey !== undefined) return memoryKey
  try { return window.sessionStorage.getItem(KEY_STORAGE) || '' } catch { return '' }
}

export function setApiKey(key: string): void {
  memoryKey = key
  try {
    if (key) window.sessionStorage.setItem(KEY_STORAGE, key)
    else window.sessionStorage.removeItem(KEY_STORAGE)
  } catch { /* Private browsing may disable storage; use tab memory. */ }
  window.dispatchEvent(new Event(AUTH_CHANGED))
}

export function requireAuthentication(): void {
  window.dispatchEvent(new Event(AUTH_REQUIRED))
}

export function apiPath(path: string): string {
  return `${import.meta.env.DEV ? '/api' : ''}${path}`
}

export function eventSocketUrl(): string {
  const url = new URL(apiPath('/ws'), window.location.origin)
  url.protocol = url.protocol === 'https:' ? 'wss:' : 'ws:'
  url.searchParams.set('client', 'browser-v1')
  return url.toString()
}
