import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { useThemeStore } from '@/stores/themeStore'
import { useAppStore } from '@/stores/appStore'
import { Label } from '@/components/ui/label'
import { Switch } from '@/components/ui/switch'
import { toast } from 'sonner'
import { getToolPreferences, saveToolPreferences, type ToolPreferences } from '@/features/tools/services/toolsApi'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'

export default function SettingsPage() {
  const { t } = useTranslation()
  const { mode, setMode } = useThemeStore()
  const { language, setLanguage } = useAppStore()
  const [preferences, setPreferences] = useState<ToolPreferences | null>(null)

  useEffect(() => {
    getToolPreferences().then(setPreferences).catch((error) => toast.error(t('settings.toast_prefs_load', { error: String(error) })))
  }, [t])

  const savePreferences = async (next: ToolPreferences) => {
    setPreferences(next)
    try {
      await saveToolPreferences(next)
    } catch (error) {
      toast.error(t('settings.toast_prefs_save', { error: String(error) }))
      setPreferences(await getToolPreferences())
    }
  }

  return (
    <div className="p-6">
      <h1 className="mb-6 text-2xl font-semibold text-text-primary">
        {t('sidebar.settings')}
      </h1>

      <div className="max-w-md space-y-6">
        <div className="space-y-2">
          <Label>{t('settings.theme')}</Label>
          <Select value={mode} onValueChange={(v) => void setMode(v as 'light' | 'dark' | 'system')}>
            <SelectTrigger>
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value="light">{t('settings.theme_light')}</SelectItem>
              <SelectItem value="dark">{t('settings.theme_dark')}</SelectItem>
              <SelectItem value="system">{t('settings.theme_system')}</SelectItem>
            </SelectContent>
          </Select>
        </div>

        <div className="flex items-center justify-between border-t border-border pt-6">
          <div>
            <Label htmlFor="auto-detect">{t('settings.auto_detect')}</Label>
            <p className="text-sm text-text-muted">{t('settings.auto_detect_desc')}</p>
          </div>
          <Switch
            id="auto-detect"
            checked={preferences?.auto_detect ?? true}
            disabled={!preferences}
            onCheckedChange={(auto_detect) => preferences && void savePreferences({ ...preferences, auto_detect })}
          />
        </div>

        <div className="space-y-2">
          <Label>{t('settings.language')}</Label>
          <Select value={language} onValueChange={setLanguage}>
            <SelectTrigger>
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value="zh-CN">中文</SelectItem>
              <SelectItem value="en-US">English</SelectItem>
            </SelectContent>
          </Select>
        </div>
      </div>
    </div>
  )
}
