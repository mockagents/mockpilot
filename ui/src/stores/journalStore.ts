import { create } from 'zustand'
import type { ServeEvent } from '../api/types'
import * as api from '../api/client'

interface JournalState {
  events: ServeEvent[]
  total: number
  loading: boolean
  error: string | null
  fetchEvents: (limit?: number, offset?: number) => Promise<void>
  clearJournal: () => Promise<void>
}

export const useJournalStore = create<JournalState>((set) => ({
  events: [],
  total: 0,
  loading: false,
  error: null,
  fetchEvents: async (limit = 50, offset = 0) => {
    set({ loading: true, error: null })
    try {
      const { events, total } = await api.getJournal(limit, offset)
      set({ events, total, loading: false })
    } catch (e) {
      set({ error: (e as Error).message, loading: false })
    }
  },
  clearJournal: async () => {
    await api.clearJournal()
    set({ events: [], total: 0 })
  },
}))
