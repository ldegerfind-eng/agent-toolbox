import { create } from 'zustand'
import { getSettings, saveSettings } from '@/services/settingsApi'

type ThemeMode = 'light' | 'dark' | 'system'
type ResolvedTheme = 'light' | 'dark'

function getSystemTheme(): ResolvedTheme {
  return window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light'
}

function resolveTheme(mode: ThemeMode): ResolvedTheme {
  return mode === 'system' ? getSystemTheme() : mode
}

interface ThemeState {
  mode: ThemeMode
  resolvedTheme: ResolvedTheme
  isInitialized: boolean
  initTheme: () => Promise<void>
  setMode: (mode: ThemeMode) => Promise<void>
  updateResolvedTheme: (theme: ResolvedTheme) => void
}

export const useThemeStore = create<ThemeState>((set, get) => ({
  mode: 'system',
  resolvedTheme: getSystemTheme(),
  isInitialized: false,

  initTheme: async () => {
    try {
      const settings = await getSettings()
      const mode: ThemeMode = (settings as any).theme || 'system'
      set({ mode, resolvedTheme: resolveTheme(mode), isInitialized: true })
    } catch {
      const mode: ThemeMode = 'system'
      set({ mode, resolvedTheme: resolveTheme(mode), isInitialized: true })
    }
  },

  setMode: async (mode: ThemeMode) => {
    set({ mode, resolvedTheme: resolveTheme(mode) })
    await saveSettings({ theme: mode })
  },

  updateResolvedTheme: (theme: ResolvedTheme) => {
    if (get().mode === 'system') {
      set({ resolvedTheme: theme })
    }
  },
}))
