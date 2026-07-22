import type { Tool } from '../types'
import type { ToolGroup } from '../types'
import { Card, CardContent } from '@/components/ui/card'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from '@/components/ui/dropdown-menu'
import { Play, Download, MoreHorizontal, Pencil, Trash2, Trash, Layers } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import type { MouseEvent } from 'react'
import { getToolIconUrl, getCategoryIcon } from '@/lib/utils'

interface ToolCardProps {
  tool: Tool
  groups?: ToolGroup[]
  onInstall: (id: string) => void
  onUninstall: (id: string) => void
  onLaunch: (id: string) => void
  onEdit: (tool: Tool) => void
  onDelete: (id: string) => void
}

export default function ToolCard({ tool, groups = [], onInstall, onUninstall, onLaunch, onEdit, onDelete }: ToolCardProps) {
  const { t } = useTranslation()
  const isInstalled = tool.status === 'installed'
  const isInstalling = tool.status === 'installing'
  const stopNavigation = (event: MouseEvent) => event.stopPropagation()
  const iconUrl = getToolIconUrl(tool.icon_value, tool.homepage)
  const CategoryIcon = getCategoryIcon(tool.category)
  const groupName = tool.group_id ? groups.find((g) => g.id === tool.group_id)?.name : undefined

  return (
    <Card className="group relative min-h-44 border-border-card bg-bg-card py-0 transition-all hover:-translate-y-0.5 hover:border-brand-primary/40 hover:shadow-lg hover:shadow-brand-glow">
      <CardContent className="flex h-full flex-col gap-3 p-4">
        <div className="flex items-start gap-3">
          <div className="flex h-14 w-14 shrink-0 items-center justify-center rounded-md border border-border bg-bg-hover">
            {iconUrl ? (
              <img src={iconUrl} alt="" className="h-10 w-10 rounded object-contain" />
            ) : (
              <CategoryIcon className="h-7 w-7 text-brand-primary" />
            )}
          </div>
          <div className="min-w-0 flex-1">
            <div className="flex items-center gap-2">
              <h3 className="truncate text-base font-semibold text-text-primary">{tool.name}</h3>
              {isInstalled && <span className="h-1.5 w-1.5 shrink-0 rounded-full bg-status-success" />}
              {isInstalling && <span className="h-1.5 w-1.5 shrink-0 animate-pulse rounded-full bg-brand-primary" />}
            </div>
            {tool.description ? (
              <p className="mt-1 line-clamp-2 text-sm leading-snug text-text-muted">{tool.description}</p>
            ) : (
              <div className="mt-1 min-h-9" />
            )}
          </div>
          <DropdownMenu>
            <DropdownMenuTrigger asChild>
              <Button variant="ghost" size="icon" className="h-7 w-7 opacity-0 group-hover:opacity-100" onClick={stopNavigation}>
                <MoreHorizontal className="h-4 w-4" />
              </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end">
              <DropdownMenuItem onClick={(event) => { stopNavigation(event); onEdit(tool) }}>
                <Pencil className="mr-2 h-4 w-4" />{t('tools.edit')}
              </DropdownMenuItem>
              {isInstalled && (
                <DropdownMenuItem onClick={(event) => { stopNavigation(event); onUninstall(tool.id) }}>
                  <Trash className="mr-2 h-4 w-4" />{t('tools.uninstall')}
                </DropdownMenuItem>
              )}
              <DropdownMenuItem className="text-status-error" onClick={(event) => { stopNavigation(event); onDelete(tool.id) }}>
                <Trash2 className="mr-2 h-4 w-4" />{t('tools.delete')}
              </DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
        </div>

        <div className="flex flex-wrap gap-1">
          {isInstalled && (
            <Badge variant="secondary" className="bg-status-success/10 text-status-success text-[10px]">{t('tools.installed')}</Badge>
          )}
          {isInstalling && (
            <Badge variant="secondary" className="bg-brand-primary/10 text-brand-primary text-[10px]">{t('tools.installing')}</Badge>
          )}
          {!isInstalled && !isInstalling && (
            <Badge variant="secondary" className="text-text-muted text-[10px]">{t('tools.not_installed')}</Badge>
          )}
          {groupName && (
            <Badge variant="outline" className="text-[10px] border-brand-primary/30 text-brand-primary"><Layers className="mr-0.5 h-2.5 w-2.5" />{groupName}</Badge>
          )}
          {tool.tags?.slice(0, 3).map((tag) => (
            <Badge key={tag} variant="outline" className="text-[10px] text-text-muted">{tag}</Badge>
          ))}
        </div>

        <div className="mt-auto flex gap-2">
          {isInstalled ? (
            <Button size="sm" variant="secondary" className="flex-1 h-8 text-xs" onClick={(event) => { stopNavigation(event); onLaunch(tool.id) }}>
              <Play className="mr-1 h-3.5 w-3.5" />{t('tools.launch')}
            </Button>
          ) : isInstalling ? (
            <Button size="sm" variant="secondary" className="flex-1 h-8 text-xs" disabled>{t('tools.installing')}</Button>
          ) : (
            <Button size="sm" className="flex-1 h-8 text-xs" onClick={(event) => { stopNavigation(event); onInstall(tool.id) }}>
              <Download className="mr-1 h-3.5 w-3.5" />{t('tools.install')}
            </Button>
          )}
        </div>
      </CardContent>
    </Card>
  )
}
