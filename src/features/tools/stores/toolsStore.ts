import { create } from 'zustand'
import type { Tool } from '../types'
import * as api from '../services/toolsApi'
import { normalizeTools } from '../utils/toolEnrichment'

interface ToolsState {
  tools: Tool[]
  loading: boolean
  error: string | null
  loadTools: () => Promise<void>
  addTool: (tool: Tool) => void
  removeTool: (id: string) => void
  updateToolInList: (tool: Tool) => void
}

export const useToolsStore = create<ToolsState>((set) => ({
  tools: [],
  loading: false,
  error: null,

  loadTools: async () => {
    set({ loading: true, error: null })
    try {
      const tools = await api.getToolList()
      set({ tools: normalizeTools(tools), loading: false })
    } catch (e) {
      set({ error: String(e), loading: false })
    }
  },

  addTool: (tool: Tool) => {
    set((s) => ({ tools: normalizeTools([tool, ...s.tools]) }))
  },

  removeTool: (id: string) => {
    set((s) => ({ tools: s.tools.filter((t) => t.id !== id) }))
  },

  updateToolInList: (tool: Tool) => {
    set((s) => ({
      tools: normalizeTools(s.tools.map((t) => (t.id === tool.id ? tool : t))),
    }))
  },
}))
