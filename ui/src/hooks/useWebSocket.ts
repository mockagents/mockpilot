import { useEffect, useRef, useState, useCallback } from 'react'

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
    url = `${window.location.protocol === 'https:' ? 'wss' : 'ws'}://${window.location.hostname}:8081/ws`,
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
    const wsUrl = eventFilter?.length
      ? `${url}?events=${eventFilter.join(',')}`
      : url

    let ws: WebSocket
    try {
      ws = new WebSocket(wsUrl)
    } catch {
      // WebSocket constructor can throw if URL is invalid
      setStatus('disconnected')
      return
    }
    wsRef.current = ws

    ws.onopen = () => {
      setStatus('connected')
      reconnectAttemptRef.current = 0
    }

    ws.onmessage = (event) => {
      try {
        const data = JSON.parse(event.data) as WebSocketEvent
        setLastEvent(data)
        onMessageRef.current?.(data)
      } catch {
        // Ignore malformed messages
      }
    }

    ws.onclose = () => {
      setStatus('disconnected')
      wsRef.current = null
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
    return () => {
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
