import { create } from 'zustand'
import type { StubMapping } from '../api/types'
import * as api from '../api/client'

interface StubState {
  stubs: StubMapping[]
  loading: boolean
  error: string | null
  searchQuery: string
  methodFilter: string | null
  setSearchQuery: (query: string) => void
  setMethodFilter: (method: string | null) => void
  fetchStubs: () => Promise<void>
  createStub: (stub: Partial<StubMapping>) => Promise<StubMapping>
  deleteStub: (id: string) => Promise<void>
  batchDelete: (ids: string[]) => Promise<number>
}

export const useStubStore = create<StubState>((set, get) => ({
  stubs: [],
  loading: false,
  error: null,
  searchQuery: '',
  methodFilter: null,
  setSearchQuery: (query) => set({ searchQuery: query }),
  setMethodFilter: (method) => set({ methodFilter: method }),
  fetchStubs: async () => {
    set({ loading: true, error: null })
    try {
      const { stubs } = await api.listStubs()
      set({ stubs, loading: false })
    } catch (e) {
      set({ error: (e as Error).message, loading: false })
    }
  },
  createStub: async (stub) => {
    const created = await api.createStub(stub)
    await get().fetchStubs()
    return created
  },
  deleteStub: async (id) => {
    await api.deleteStub(id)
    await get().fetchStubs()
  },
  batchDelete: async (ids) => {
    const { deleted } = await api.batchDeleteStubs(ids)
    await get().fetchStubs()
    return deleted
  },
}))
