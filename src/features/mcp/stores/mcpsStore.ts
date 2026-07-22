import { create } from 'zustand'
import type { McpServer } from '../types'
import * as api from '../services/mcpsApi'

interface McpState {
  mcps: McpServer[]
  loading: boolean
  error: string | null
  loadMcps: () => Promise<void>
  addMcp: (mcp: McpServer) => void
  removeMcp: (id: string) => void
  updateMcpInList: (mcp: McpServer) => void
}

export const useMcpStore = create<McpState>((set) => ({
  mcps: [],
  loading: false,
  error: null,
  loadMcps: async () => {
    set({ loading: true, error: null })
    try {
      const mcps = await api.getMcpList()
      set({ mcps, loading: false })
    } catch (error) {
      set({ loading: false, error: String(error) })
    }
  },
  addMcp: (mcp) => set((s) => ({ mcps: [mcp, ...s.mcps] })),
  removeMcp: (id) => set((s) => ({ mcps: s.mcps.filter((m) => m.id !== id) })),
  updateMcpInList: (mcp) => set((s) => ({ mcps: s.mcps.map((m) => (m.id === mcp.id ? mcp : m)) })),
}))
