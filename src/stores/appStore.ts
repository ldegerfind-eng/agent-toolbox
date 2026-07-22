import { create } from 'zustand'
import { getSettings, saveSettings } from '@/services/settingsApi'

interface AppState {
  language: string
  isInitialized: boolean
  initApp: () => Promise<void>
  setLanguage: (language: string) => Promise<void>
}

export const useAppStore = create<AppState>((set, get) => ({
  language: 'zh-CN',
  isInitialized: false,

  initApp: async () => {
    if (get().isInitialized) return
    try {
      const settings = await getSettings()
      set({ language: settings.language || 'zh-CN', isInitialized: true })
    } catch {
      set({ isInitialized: true })
    }
  },

  setLanguage: async (language: string) => {
    set({ language })
    try {
      await saveSettings({ language })
    } catch (error) {
      console.error('Failed to save language preference', error)
    }
  },
}))
