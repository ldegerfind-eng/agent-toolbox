export interface AppSettings {
  language?: string
  theme?: 'light' | 'dark' | 'system'
}

export async function getSettings(): Promise<AppSettings> {
  const { invoke } = await import('@tauri-apps/api/core')
  return invoke<AppSettings>('get_settings')
}

export async function saveSettings(settings: AppSettings): Promise<void> {
  const { invoke } = await import('@tauri-apps/api/core')
  await invoke('save_settings', { settings })
}
