import { useEffect, useState } from 'react'
import { useParams, useNavigate, useLocation } from 'react-router-dom'
import { useTranslation } from 'react-i18next'
import { ArrowLeft, Play, Download, Pencil, Trash2, FolderSearch, CheckCircle } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Badge } from '@/components/ui/badge'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import { Separator } from '@/components/ui/separator'
import { Skeleton } from '@/components/ui/skeleton'
import { Dialog, DialogContent, DialogHeader, DialogTitle, DialogFooter } from '@/components/ui/dialog'
import { toast } from 'sonner'
import { getToolIconUrl, getCategoryIcon } from '@/lib/utils'
import type { Tool, CreateToolPayload, UpdateToolPayload, ToolGroup } from '../types'
import * as api from '../services/toolsApi'
import AddToolDialog from '../components/AddToolDialog'
import InstallDialog from '../components/InstallDialog'
import { enrichTool } from '../utils/toolEnrichment'

export default function ToolDetailPage() {
  const { id } = useParams<{ id: string }>()
  const navigate = useNavigate()
  const location = useLocation()
  const backToTools = `/tools${location.search}`
  const { t } = useTranslation()
  const [tool, setTool] = useState<Tool | null>(null)
  const [loading, setLoading] = useState(true)
  const [loadError, setLoadError] = useState<string | null>(null)
  const [editOpen, setEditOpen] = useState(false)
  const [deleteOpen, setDeleteOpen] = useState(false)
  const [installOpen, setInstallOpen] = useState(false)
  const [groups, setGroups] = useState<ToolGroup[]>([])

  useEffect(() => {
    if (!id) return
    setLoading(true)
    setLoadError(null)
    Promise.all([
      api.getToolDetail(id),
      import('../services/toolsApi').then((m) => m.getToolGroups()),
    ]).then(([t, g]) => {
      setTool(enrichTool(t))
      setGroups(g)
    })
      .catch((error) => setLoadError(String(error)))
      .finally(() => setLoading(false))
  }, [id])

  const handleLaunch = async () => {
    if (!tool) return
    try {
      await api.launchTool(tool.id)
      toast.success(t('tools.toast_launched'))
    } catch (e) {
      toast.error(t('tools.toast_launch_failed', { error: String(e) }))
    }
  }

  const handleInstall = async (methodId?: string) => {
    if (!tool) return
    setInstallOpen(true)
    try {
      await api.installTool(tool.id, methodId)
      setTool(enrichTool(await api.getToolDetail(tool.id)))
      toast.success(t('tools.toast_installed'))
    } catch (e) {
      toast.error(t('tools.toast_install_failed', { error: String(e) }))
    } finally {
      setInstallOpen(false)
    }
  }

  const handleDelete = async () => {
    if (!tool) return
    try {
      await api.deleteTool(tool.id)
      toast.success(t('tools.toast_removed'))
      navigate(backToTools)
    } catch (e) {
      toast.error(t('tools.toast_delete_failed', { error: String(e) }))
    }
  }

  const handleDetect = async () => {
    if (!tool) return
    try {
      await api.detectTools()
      const found = await api.scanAgents()
      const current = found.find((item) => item.name.toLowerCase() === tool.name.toLowerCase())
      if (current) {
        await api.markAsInstalled(tool.id, current.install_path)
      }
      const updated = enrichTool(await api.getToolDetail(tool.id))
      setTool(updated)
      toast.success(t('tools.scan_complete', { added: 0, marked: 0 }))
    } catch (e) {
      toast.error(t('tools.scan_failed', { error: String(e) }))
    }
  }

  const handleEdit = async (payload: CreateToolPayload) => {
    if (!tool) return
    try {
      const updated = enrichTool(await api.updateTool(tool.id, payload as UpdateToolPayload))
      setTool(updated)
      toast.success(t('tools.toast_updated'))
    } catch (e) {
      toast.error(t('tools.toast_update_failed', { error: String(e) }))
      throw e
    }
  }

  if (loading) {
    return (
      <div className="p-6">
        <Skeleton className="mb-4 h-8 w-48" />
        <Skeleton className="h-64 w-full rounded-xl" />
      </div>
    )
  }

  if (loadError) {
    return (
      <div className="flex h-full flex-col items-center justify-center gap-4 p-6">
        <p className="text-text-muted">{t('tools.toast_load_failed', { error: loadError })}</p>
        <Button variant="outline" onClick={() => navigate(backToTools)}>{t('tools.back_to_tools')}</Button>
      </div>
    )
  }

  if (!tool) {
    return (
      <div className="flex h-full items-center justify-center p-6">
        <p className="text-text-muted">Tool not found</p>
      </div>
    )
  }

  const handleMarkInstalled = async () => {
    if (!tool) return
    try {
      const updated = await api.markAsInstalled(tool.id)
      setTool(enrichTool(updated))
      toast.success(t('tools.toast_marked_installed'))
    } catch (e) { toast.error(String(e)) }
  }

  const isInstalled = tool.status === 'installed'
  const CategoryIcon = getCategoryIcon(tool.category)

  return (
    <div className="p-6">
      <button
        onClick={() => navigate(backToTools)}
        className="mb-4 flex items-center gap-1 text-sm text-text-secondary hover:text-text-primary"
      >
        <ArrowLeft className="h-4 w-4" />
        {t('tools.back_to_tools')}
      </button>

      <div className="grid gap-6 lg:grid-cols-3">
        <div className="lg:col-span-2 space-y-6">
          <Card>
            <CardHeader>
              <div className="flex items-start justify-between">
                <div className="flex items-center gap-4">
                  <div className="flex h-14 w-14 items-center justify-center rounded-md border border-border bg-bg-hover text-2xl">
                    {(() => {
                      const iconUrl = getToolIconUrl(tool.icon_value, tool.homepage)
                      return iconUrl ? (
                        <img src={iconUrl} alt="" className="h-10 w-10 rounded object-contain" />
                      ) : (
                        <CategoryIcon className="h-7 w-7 text-brand-primary" />
                      )
                    })()}
                  </div>
                  <div>
                    <CardTitle className="text-xl">{tool.name}</CardTitle>
                    {tool.description && (
                      <p className="mt-1 text-text-secondary">{tool.description}</p>
                    )}
                  </div>
                </div>
                <div className="flex gap-2">
                  <Button size="sm" variant="outline" onClick={() => setEditOpen(true)}>
                    <Pencil className="mr-1 h-4 w-4" />
                    {t('tools.edit')}
                  </Button>
                  {isInstalled ? (
                    <Button size="sm" onClick={handleLaunch}>
                      <Play className="mr-1 h-4 w-4" />
                      {t('tools.launch')}
                    </Button>
                  ) : (
                    <>
                      <Button size="sm" onClick={() => handleInstall()}>
                        <Download className="mr-1 h-4 w-4" />
                        {t('tools.install')}
                      </Button>
                      {tool.install_methods.some((m) => m.type === 'manual') && (
                        <Button size="sm" variant="outline" onClick={handleMarkInstalled}>
                          <CheckCircle className="mr-1 h-4 w-4" />
                          {t('tools.mark_installed')}
                        </Button>
                      )}
                    </>
                  )}
                  <Button size="sm" variant="destructive" onClick={() => setDeleteOpen(true)}>
                    <Trash2 className="h-4 w-4" />
                  </Button>
                </div>
              </div>
            </CardHeader>
            <CardContent>
              <div className="mb-4 flex flex-wrap gap-2">
                <Badge variant={isInstalled ? 'secondary' : 'outline'} className={isInstalled ? 'bg-status-success/10 text-status-success' : ''}>
                  {isInstalled ? t('tools.installed') : t('tools.not_installed')}
                </Badge>
                {tool.tags?.map((tag) => (
                  <Badge key={tag} variant="outline">{tag}</Badge>
                ))}
              </div>

              {isInstalled && (
                <div className="mb-4 flex items-center gap-2 text-sm text-text-secondary">
                  <FolderSearch className="h-4 w-4" />
                  <span className="font-mono text-xs">{tool.install_path || t('tools.status_unknown')}</span>
                  {tool.installed_version && (
                    <Badge variant="outline" className="text-xs">v{tool.installed_version}</Badge>
                  )}
                </div>
              )}

              {tool.homepage && (
                <a href={tool.homepage} target="_blank" rel="noreferrer" className="text-sm text-brand-primary hover:underline">
                  {tool.homepage}
                </a>
              )}
            </CardContent>
          </Card>

          {tool.install_methods.length > 0 && (
            <Card>
              <CardHeader><CardTitle className="text-base">{t('tools.install_method')}</CardTitle></CardHeader>
              <CardContent className="space-y-2">
                {tool.install_methods.map((m) => (
                  <div key={m.id} className="flex items-center justify-between rounded-lg border border-border p-3">
                    <div className="flex items-center gap-3">
                      <Badge>{m.type}</Badge>
                      <Badge variant="outline">{m.platform}</Badge>
                      <span className="font-mono text-sm text-text-secondary">
                        {m.type === 'winget' || m.type === 'brew'
                          ? (m.config as Record<string, string>)?.package || '-'
                          : m.type === 'download'
                            ? ((m.config as Record<string, string>)?.url || '').slice(0, 50) + '...'
                            : 'Manual'}
                      </span>
                    </div>
                    {!isInstalled && (
                      <Button size="sm" variant="outline" onClick={() => handleInstall(m.id)}>
                        Install
                      </Button>
                    )}
                  </div>
                ))}
              </CardContent>
            </Card>
          )}

          {tool.detect_paths.length > 0 && (
            <Card>
              <CardHeader><CardTitle className="text-base">{t('tools.detect_path')}</CardTitle></CardHeader>
              <CardContent>
                <div className="space-y-1">
                  {tool.detect_paths.map((path, i) => (
                    <p key={i} className="font-mono text-xs text-text-secondary">{path}</p>
                  ))}
                </div>
              </CardContent>
            </Card>
          )}

          {(tool.executable || tool.executable_path || tool.working_dir || tool.launch_args?.length) && (
            <Card>
              <CardHeader><CardTitle className="text-base">启动配置</CardTitle></CardHeader>
              <CardContent className="space-y-3 text-sm text-text-secondary">
                {tool.executable && (
                  <div>
                    <p className="mb-1 text-xs text-text-muted">可执行文件</p>
                    <p className="break-all font-mono text-xs">{tool.executable}</p>
                  </div>
                )}
                {tool.executable_path && (
                  <div>
                    <p className="mb-1 text-xs text-text-muted">可执行文件路径</p>
                    <p className="break-all font-mono text-xs">{tool.executable_path}</p>
                  </div>
                )}
                {tool.working_dir && (
                  <div>
                    <p className="mb-1 text-xs text-text-muted">工作目录</p>
                    <p className="break-all font-mono text-xs">{tool.working_dir}</p>
                  </div>
                )}
                {tool.launch_args?.length ? (
                  <div>
                    <p className="mb-1 text-xs text-text-muted">启动参数</p>
                    <p className="break-all font-mono text-xs">{tool.launch_args.join(' ')}</p>
                  </div>
                ) : null}
              </CardContent>
            </Card>
          )}
        </div>

        <div className="space-y-4">
          <Card>
            <CardHeader><CardTitle className="text-sm">{t('tools.info')}</CardTitle></CardHeader>
            <CardContent className="space-y-2 text-sm text-text-secondary">
              <div className="flex justify-between">
                <span>{t('tools.category')}</span>
                <span>{t(`tools.categories.${tool.category}` as any)}</span>
              </div>
              <div className="flex justify-between">
                <span>{t('common.status')}</span>
                <span className={isInstalled ? 'text-status-success' : ''}>{tool.status}</span>
              </div>
              <div className="flex justify-between">
                <span>{t('tools.custom')}</span>
                <span>{tool.is_custom ? t('tools.yes') : t('tools.no')}</span>
              </div>
              <Separator />
              <div className="flex justify-between">
                <span>{t('tools.created')}</span>
                <span>{new Date(tool.created_at).toLocaleDateString()}</span>
              </div>
              <div className="flex justify-between">
                <span>{t('tools.updated')}</span>
                <span>{new Date(tool.updated_at).toLocaleDateString()}</span>
              </div>
            </CardContent>
          </Card>

          <div className="flex flex-col gap-2">
            <Button variant="outline" onClick={handleDetect}>
              <FolderSearch className="mr-2 h-4 w-4" />
              {t('tools.scan')}
            </Button>
          </div>
        </div>
      </div>

      <AddToolDialog
        open={editOpen}
        onClose={() => setEditOpen(false)}
        onSubmit={handleEdit}
        editingTool={tool}
        groups={groups}
      />

      <InstallDialog
        open={installOpen}
        toolId={tool.id}
        onClose={() => setInstallOpen(false)}
      />

      <Dialog open={deleteOpen} onOpenChange={setDeleteOpen}>
        <DialogContent>
          <DialogHeader><DialogTitle>{t('tools.delete')}</DialogTitle></DialogHeader>
          <p className="text-sm text-text-secondary">{t('tools.delete_confirm', { name: tool?.name })}</p>
          <DialogFooter>
            <Button variant="outline" onClick={() => setDeleteOpen(false)}>{t('common.cancel')}</Button>
            <Button variant="destructive" onClick={handleDelete}>{t('common.delete')}</Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </div>
  )
}
