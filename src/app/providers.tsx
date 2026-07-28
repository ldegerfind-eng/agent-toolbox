import type { PropsWithChildren } from 'react'
import { useEffect, useState } from 'react'
import { I18nextProvider } from 'react-i18next'
import { RouterProvider } from 'react-router-dom'
import { TooltipProvider } from '@/components/ui/tooltip'
import { Toaster } from '@/components/ui/sonner'
import { useAppStore } from '@/stores/appStore'
import { useThemeStore } from '@/stores/themeStore'
import { useToolsStore } from '@/features/tools/stores/toolsStore'
import { useSkillsStore } from '@/features/skills/stores/skillsStore'
import { useMcpStore } from '@/features/mcp/stores/mcpsStore'
import { useArtifactsStore } from '@/features/artifacts/stores/artifactsStore'
import { detectTools, getToolPreferences } from '@/features/tools/services/toolsApi'
import i18n from '@/i18n'
import { router } from './routes'

export function Providers({ children }: PropsWithChildren) {
  return (
    <I18nextProvider i18n={i18n}>
      <TooltipProvider>
        {children}
        <Toaster />
      </TooltipProvider>
    </I18nextProvider>
  )
}

export function AppInitializer() {
  const [ready, setReady] = useState(false)
  const { initApp, language } = useAppStore()
  const { initTheme, resolvedTheme } = useThemeStore()

  useEffect(() => {
    (async () => {
      await initApp()
      await initTheme()
      await Promise.all([
        useToolsStore.getState().loadTools(),
        useSkillsStore.getState().loadSkills(),
        useMcpStore.getState().loadMcps(),
        useArtifactsStore.getState().loadArtifacts(),
      ])
      setReady(true)
      try {
        const preferences = await getToolPreferences()
        if (preferences.auto_detect) {
          try {
            await detectTools()
            await useToolsStore.getState().loadTools()
          } catch {
            // Status refresh must not prevent the application from opening.
          }
        }
      } catch {
        // Preferences must not prevent the application from opening.
      }
    })()
  }, [initApp, initTheme])

  useEffect(() => {
    if (i18n.language !== language) {
      i18n.changeLanguage(language)
    }
  }, [language])

  useEffect(() => {
    document.documentElement.classList.toggle('dark', resolvedTheme === 'dark')
    document.documentElement.classList.toggle('light', resolvedTheme === 'light')
    document.documentElement.style.colorScheme = resolvedTheme
  }, [resolvedTheme])

  useEffect(() => {
    const mq = window.matchMedia('(prefers-color-scheme: dark)')
    const handler = (e: MediaQueryListEvent) => {
      useThemeStore.getState().updateResolvedTheme(e.matches ? 'dark' : 'light')
    }
    mq.addEventListener('change', handler)
    return () => mq.removeEventListener('change', handler)
  }, [])

  if (!ready) {
    return (
      <div className="flex h-screen w-screen items-center justify-center bg-bg-base">
        <div className="h-8 w-8 animate-spin rounded-full border-2 border-brand-primary border-t-transparent" />
      </div>
    )
  }

  return <RouterProvider router={router} />
}
