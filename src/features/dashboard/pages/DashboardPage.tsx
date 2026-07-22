import { useNavigate } from 'react-router-dom'
import { useTranslation } from 'react-i18next'
import { Wrench, Package, Plug, ArrowRight } from 'lucide-react'
import { Card, CardContent } from '@/components/ui/card'
import { Button } from '@/components/ui/button'
import { useToolsStore } from '@/features/tools/stores/toolsStore'
import { useSkillsStore } from '@/features/skills/stores/skillsStore'
import { useMcpStore } from '@/features/mcp/stores/mcpsStore'

export default function DashboardPage() {
  const { t } = useTranslation()
  const navigate = useNavigate()
  const tools = useToolsStore((s) => s.tools)
  const skills = useSkillsStore((s) => s.skills)
  const mcps = useMcpStore((s) => s.mcps)
  const toolsInstalled = tools.filter((t) => t.status === 'installed').length

  return (
    <div className="mx-auto max-w-2xl p-6">
      <h1 className="mb-2 text-2xl font-semibold text-text-primary">{t('dashboard.title')}</h1>
      <p className="mb-8 text-text-secondary">{t('dashboard.subtitle')}</p>

      <div className="mb-8 grid grid-cols-3 gap-4">
        <Card className="cursor-pointer transition-shadow hover:shadow-md" onClick={() => navigate('/tools')}>
          <CardContent className="flex items-center justify-between p-4">
            <div>
              <p className="text-sm text-text-muted">{t('sidebar.tools')}</p>
              <p className="text-2xl font-bold text-text-primary">{tools.length}</p>
              {toolsInstalled > 0 && (
                <p className="text-xs text-status-success">{t('dashboard.installed_count', { count: toolsInstalled })}</p>
              )}
            </div>
            <div className="flex h-12 w-12 items-center justify-center rounded-xl bg-brand-primary/10">
              <Wrench className="h-6 w-6 text-brand-primary" />
            </div>
          </CardContent>
        </Card>

        <Card className="cursor-pointer transition-shadow hover:shadow-md" onClick={() => navigate('/skills')}>
          <CardContent className="flex items-center justify-between p-4">
            <div>
              <p className="text-sm text-text-muted">{t('sidebar.skills')}</p>
              <p className="text-2xl font-bold text-text-primary">{skills.length}</p>
            </div>
            <div className="flex h-12 w-12 items-center justify-center rounded-xl bg-status-success/10">
              <Package className="h-6 w-6 text-status-success" />
            </div>
          </CardContent>
        </Card>

        <Card className="cursor-pointer transition-shadow hover:shadow-md" onClick={() => navigate('/mcp')}>
          <CardContent className="flex items-center justify-between p-4">
            <div>
              <p className="text-sm text-text-muted">{t('sidebar.mcp')}</p>
              <p className="text-2xl font-bold text-text-primary">{mcps.length}</p>
            </div>
            <div className="flex h-12 w-12 items-center justify-center rounded-xl bg-orange-500/10">
              <Plug className="h-6 w-6 text-orange-500" />
            </div>
          </CardContent>
        </Card>
      </div>

      <Card>
        <CardContent className="p-4">
          <h2 className="mb-4 text-sm font-semibold text-text-primary">{t('dashboard.quick_actions')}</h2>
          <div className="flex flex-wrap gap-2">
            <Button variant="outline" size="sm" onClick={() => navigate('/tools')}>
              <Wrench className="mr-1 h-4 w-4" />
              {t('dashboard.manage_tools')}
              <ArrowRight className="ml-1 h-3 w-3" />
            </Button>
            <Button variant="outline" size="sm" onClick={() => navigate('/skills')}>
              <Package className="mr-1 h-4 w-4" />
              {t('dashboard.manage_skills')}
              <ArrowRight className="ml-1 h-3 w-3" />
            </Button>
            <Button variant="outline" size="sm" onClick={() => navigate('/mcp')}>
              <Plug className="mr-1 h-4 w-4" />
              {t('dashboard.manage_mcp')}
              <ArrowRight className="ml-1 h-3 w-3" />
            </Button>
          </div>
        </CardContent>
      </Card>
    </div>
  )
}
