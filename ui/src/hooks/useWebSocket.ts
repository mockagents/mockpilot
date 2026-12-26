import { useEffect, useRef, useState, useCallback } from 'react'
import { AUTH_CHANGED, eventSocketUrl, getApiKey, requireAuthentication } from '../api/connection'

export type ConnectionStatus = 'connecting' | 'connected' | 'disconnected'

export interface WebSocketEvent {
  type: string
  data: Record<string, unknown>
  timestamp: string
}

export interface UseWebSocketOptions {
  url?: string
  onMessage?: (event: WebSocketEvent) => void
  eventFilter?: string[]
  enabled?: boolean
}

export function useWebSocket(options: UseWebSocketOptions = {}) {
  const {
    url = eventSocketUrl(),
    onMessage,
    eventFilter,
    enabled = true,
  } = options

  const [status, setStatus] = useState<ConnectionStatus>('disconnected')
  const [lastEvent, setLastEvent] = useState<WebSocketEvent | null>(null)
  const wsRef = useRef<WebSocket | null>(null)
  const reconnectTimeoutRef = useRef<number | undefined>(undefined)
  const reconnectAttemptRef = useRef<number>(0)
  const onMessageRef = useRef(onMessage)

  // Keep callback ref up to date without triggering reconnects
  useEffect(() => {
    onMessageRef.current = onMessage
  }, [onMessage])

  const connect = useCallback(() => {
    if (!enabled) return

    // Clean up any existing connection
    if (wsRef.current) {
      wsRef.current.onclose = null
      wsRef.current.close()
    }

    setStatus('connecting')
    let ws: WebSocket
    try {
      const wsUrl = new URL(url)
      if (eventFilter?.length) wsUrl.searchParams.set('events', eventFilter.join(','))
      ws = new WebSocket(wsUrl.toString())
    } catch {
      // WebSocket constructor can throw if URL is invalid
      setStatus('disconnected')
      return
    }
    wsRef.current = ws

    ws.onopen = () => {
      // The server sends ready only after authentication succeeds.
    }

    ws.onmessage = (event) => {
      try {
        const data = JSON.parse(event.data) as WebSocketEvent
        if (data.type === 'auth_required') {
          ws.send(JSON.stringify({ type: 'authenticate', apiKey: getApiKey() }))
          return
        }
        if (data.type === 'ready') {
          setStatus('connected')
          reconnectAttemptRef.current = 0
          onMessageRef.current?.(data)
          return
        }
        setLastEvent(data)
        onMessageRef.current?.(data)
      } catch {
        // Ignore malformed messages
      }
    }

    ws.onclose = (event) => {
      setStatus('disconnected')
      wsRef.current = null
      if (event.code === 4401) {
        requireAuthentication()
        return
      }
      // Exponential backoff: 1s, 2s, 4s, 8s, 16s, 30s max
      const delay = Math.min(
        1000 * Math.pow(2, reconnectAttemptRef.current),
        30000,
      )
      reconnectAttemptRef.current++
      reconnectTimeoutRef.current = window.setTimeout(connect, delay)
    }

    ws.onerror = () => {
      // onclose will fire after onerror, which handles reconnection
      ws.close()
    }
  }, [url, eventFilter, enabled])

  useEffect(() => {
    connect()
    const reconnect = () => {
      if (reconnectTimeoutRef.current) clearTimeout(reconnectTimeoutRef.current)
      connect()
    }
    window.addEventListener(AUTH_CHANGED, reconnect)
    return () => {
      window.removeEventListener(AUTH_CHANGED, reconnect)
      if (reconnectTimeoutRef.current) {
        clearTimeout(reconnectTimeoutRef.current)
        reconnectTimeoutRef.current = undefined
      }
      if (wsRef.current) {
        wsRef.current.onclose = null // Prevent reconnect on intentional close
        wsRef.current.close()
        wsRef.current = null
      }
      setStatus('disconnected')
    }
  }, [connect])

  return { status, lastEvent }
}
