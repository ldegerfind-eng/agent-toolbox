import { create } from 'zustand'
import type { Artifact, ArtifactListQuery, ArtifactProject } from '../types'
import * as api from '../services/artifactsApi'

const defaultQuery: ArtifactListQuery = {
  page: 1,
  pageSize: 50,
  categories: [],
  sources: [],
  statuses: [],
  tags: [],
  favoriteOnly: false,
  unclassifiedOnly: false,
  view: 'all',
  sortBy: 'created_at',
  sortDirection: 'desc',
}

interface ArtifactsState {
  artifacts: Artifact[]
  total: number
  sources: string[]
  projects: ArtifactProject[]
  query: ArtifactListQuery
  loading: boolean
  error: string | null
  setQuery: (patch: Partial<ArtifactListQuery>) => void
  loadArtifacts: () => Promise<void>
  loadProjects: () => Promise<void>
  resetQuery: () => void
}

export const useArtifactsStore = create<ArtifactsState>((set, get) => ({
  artifacts: [],
  total: 0,
  sources: [],
  projects: [],
  query: defaultQuery,
  loading: false,
  error: null,

  setQuery: (patch) => set((state) => ({
    query: {
      ...state.query,
      ...patch,
      page: patch.page ?? (Object.keys(patch).some((key) => key !== 'page') ? 1 : state.query.page),
    },
  })),

  loadArtifacts: async () => {
    set({ loading: true, error: null })
    try {
      const result = await api.getArtifacts(get().query)
      set({
        artifacts: result.items,
        total: result.total,
        sources: result.sources,
        loading: false,
      })
    } catch (error) {
      set({ error: String(error), loading: false })
    }
  },

  loadProjects: async () => {
    try {
      const result = await api.listArtifactProjects()
      set({ projects: result.items })
    } catch (error) {
      set({ error: String(error) })
    }
  },

  resetQuery: () => set({ query: { ...defaultQuery } }),
}))
