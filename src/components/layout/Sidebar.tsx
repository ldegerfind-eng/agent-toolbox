import { useState } from 'react'
import { NavLink } from 'react-router-dom'
import { Wrench, Package, Plug, Settings, LayoutDashboard, Moon, Sun, Library } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import { toast } from 'sonner'
import { cn } from '@/lib/utils'
import { useToolsStore } from '@/features/tools/stores/toolsStore'
import { useSkillsStore } from '@/features/skills/stores/skillsStore'
import { useMcpStore } from '@/features/mcp/stores/mcpsStore'
import { useThemeStore } from '@/stores/themeStore'

export default function Sidebar() {
  const { t, i18n } = useTranslation()
  const toolsCount = useToolsStore((s) => s.tools.length)
  const skillsCount = useSkillsStore((s) => s.skills.length)
  const mcpsCount = useMcpStore((s) => s.mcps.length)
  const resolvedTheme = useThemeStore((s) => s.resolvedTheme)
  const setMode = useThemeStore((s) => s.setMode)
  const [themeChanging, setThemeChanging] = useState(false)
  const isDark = resolvedTheme === 'dark'
  const nextTheme = isDark ? 'light' : 'dark'
  const nextThemeName = t(isDark ? 'settings.theme_light' : 'settings.theme_dark')
  const themeToggleLabel = i18n.language.toLowerCase().startsWith('zh')
    ? `切换至${nextThemeName}主题`
    : `Switch to ${nextThemeName} theme`

  const toggleTheme = async () => {
    setThemeChanging(true)
    try {
      await setMode(nextTheme)
    } catch (error) {
      toast.error(String(error))
    } finally {
      setThemeChanging(false)
    }
  }

  return (
    <aside className="flex h-full w-14 flex-col items-center border-r border-border bg-bg-card py-4">
      <NavLink
        to="/"
        className={({ isActive }) =>
          cn(
            'mb-6 flex h-10 w-10 items-center justify-center rounded-xl text-lg font-bold transition-colors',
            isActive ? 'bg-brand-primary text-white' : 'bg-bg-hover text-brand-primary hover:bg-brand-primary/10',
          )
        }
      >
        AT
      </NavLink>
      <nav className="flex flex-col gap-1">
        {[
          { to: '/dashboard', icon: LayoutDashboard, count: 0 },
          { to: '/tools', icon: Wrench, count: toolsCount },
          { to: '/skills', icon: Package, count: skillsCount },
          { to: '/mcp', icon: Plug, count: mcpsCount },
          { to: '/artifacts', icon: Library, count: 0 },
        ].map(({ to, icon: Icon, count }) => (
          <NavLink
            key={to}
            to={to}
            className={({ isActive }) =>
              cn(
                'relative flex h-9 w-9 items-center justify-center rounded-lg transition-colors',
                isActive
                  ? 'bg-brand-primary/10 text-brand-primary'
                  : 'text-text-muted hover:bg-bg-hover hover:text-text-primary',
              )
            }
            title={to === '/artifacts'
              ? (i18n.language.toLowerCase().startsWith('zh') ? 'Agent 产物库' : 'Artifacts')
              : t(`sidebar.${to.slice(1)}`)}
          >
            <Icon className="h-5 w-5" />
            {count > 0 && (
              <span className="absolute -bottom-0.5 -right-0.5 flex h-4 min-w-4 items-center justify-center rounded-full bg-brand-primary px-0.5 text-[10px] font-bold text-white">
                {count > 99 ? '99+' : count}
              </span>
            )}
          </NavLink>
        ))}
      </nav>
      <div className="mt-auto flex flex-col gap-1">
        <button
          type="button"
          className="flex h-11 w-11 cursor-pointer items-center justify-center rounded-lg text-text-muted transition-colors duration-200 hover:bg-bg-hover hover:text-text-primary focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-brand-primary focus-visible:ring-offset-2 focus-visible:ring-offset-bg-card disabled:cursor-wait disabled:opacity-60"
          title={themeToggleLabel}
          aria-label={themeToggleLabel}
          aria-pressed={isDark}
          disabled={themeChanging}
          onClick={() => void toggleTheme()}
        >
          {isDark ? <Sun className="h-5 w-5" aria-hidden="true" /> : <Moon className="h-5 w-5" aria-hidden="true" />}
        </button>
        <NavLink
          to="/settings"
          className={({ isActive }) =>
            cn(
              'flex h-11 w-11 items-center justify-center rounded-lg transition-colors duration-200 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-brand-primary focus-visible:ring-offset-2 focus-visible:ring-offset-bg-card',
              isActive
                ? 'bg-brand-primary/10 text-brand-primary'
                : 'text-text-muted hover:bg-bg-hover hover:text-text-primary',
            )
          }
          title={t('sidebar.settings')}
          aria-label={t('sidebar.settings')}
        >
          <Settings className="h-5 w-5" />
        </NavLink>
      </div>
    </aside>
  )
}
