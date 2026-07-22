import { useState, useEffect } from 'react'
import { useTranslation } from 'react-i18next'
import {
  Dialog,
  DialogContent,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import { Button } from '@/components/ui/button'
import { Badge } from '@/components/ui/badge'
import { Skeleton } from '@/components/ui/skeleton'
import { Plus, Check, LoaderCircle } from 'lucide-react'
import { getToolIconUrl, getCategoryIcon } from '@/lib/utils'
import type { Tool } from '../types'

interface PresetLibraryProps {
  open: boolean
  onClose: () => void
  onImport: (tools: Tool[]) => Promise<void>
  existingTools?: Tool[]
}

export default function PresetLibrary({ open, onClose, onImport, existingTools = [] }: PresetLibraryProps) {
  const { t } = useTranslation()
  const [presets, setPresets] = useState<Tool[]>([])
  const [loading, setLoading] = useState(false)
  const [imported, setImported] = useState<Set<string>>(new Set())
  const [importing, setImporting] = useState<Set<string>>(new Set())

  useEffect(() => {
    if (open) {
      setLoading(true)
      import('../services/toolsApi')
        .then((m) => m.getPresetTools())
        .then(setPresets)
        .finally(() => setLoading(false))
    }
  }, [open])

  const installedNames = new Set(existingTools.filter((tool) => tool.status === 'installed').map((tool) => tool.name.toLowerCase()))
  const existingNames = new Set(existingTools.map((tool) => tool.name.toLowerCase()))
  const isImported = (tool: Tool) => imported.has(tool.name) || existingNames.has(tool.name.toLowerCase())
  const isInstalled = (tool: Tool) => installedNames.has(tool.name.toLowerCase())

  const handleImport = async (tool: Tool) => {
    setImporting(new Set([tool.name]))
    try {
      await onImport([tool])
      setImported((prev) => new Set(prev).add(tool.name))
    } catch {
      // The parent reports the import error and refreshes the managed tool list.
    } finally {
      setImporting(new Set())
    }
  }

  const handleImportAll = async () => {
    const notImported = presets.filter((t) => !isImported(t))
    if (notImported.length === 0) return
    setImporting(new Set(notImported.map((tool) => tool.name)))
    try {
      await onImport(notImported)
      setImported(new Set([...imported, ...notImported.map((t) => t.name)]))
    } catch {
      // The parent reports the import error and refreshes the managed tool list.
    } finally {
      setImporting(new Set())
    }
  }

  return (
    <Dialog open={open} onOpenChange={(nextOpen) => {
      if (!nextOpen && importing.size === 0) onClose()
    }}>
      <DialogContent className="max-w-2xl">
        <DialogHeader>
          <DialogTitle>{t('tools.preset')}</DialogTitle>
        </DialogHeader>

        {loading ? (
          <div className="space-y-3">
            {Array.from({ length: 5 }).map((_, i) => (
              <Skeleton key={i} className="h-16 w-full rounded-lg" />
            ))}
          </div>
        ) : (
          <>
            <div className="mb-2 flex justify-end">
              <Button variant="outline" size="sm" onClick={() => void handleImportAll()} disabled={importing.size > 0}>
                {importing.size > 0
                  ? <LoaderCircle className="mr-1 h-3 w-3 animate-spin" />
                  : <Plus className="mr-1 h-3 w-3" />}
                {t('tools.import_all')}
              </Button>
            </div>
            <div className="grid max-h-[60vh] grid-cols-1 gap-3 overflow-auto pr-1 sm:grid-cols-2">
              {presets.map((tool) => {
                const iconUrl = getToolIconUrl(tool.icon_value, tool.homepage)
                const CategoryIcon = getCategoryIcon(tool.category)
                const importedOrExisting = isImported(tool)
                const installed = isInstalled(tool)
                const isImporting = importing.has(tool.name)

                return (
                  <div key={tool.name} className="flex min-h-40 flex-col rounded-lg border border-border bg-bg-card p-4 transition-colors hover:border-brand-primary/40">
                    <div className="flex items-start gap-3">
                      <div className="flex h-12 w-12 shrink-0 items-center justify-center rounded-md border border-border bg-bg-hover">
                        {iconUrl ? (
                          <img src={iconUrl} alt="" className="h-8 w-8 rounded object-contain" />
                        ) : (
                          <CategoryIcon className="h-6 w-6 text-brand-primary" />
                        )}
                      </div>
                      <div className="min-w-0 flex-1">
                        <div className="flex items-center gap-2">
                          <p className="truncate font-medium text-text-primary">{tool.name}</p>
                          {installed && <Badge variant="secondary" className="bg-status-success/10 text-[10px] text-status-success">{t('tools.installed')}</Badge>}
                        </div>
                        <p className="mt-1 line-clamp-2 text-sm text-text-muted">{tool.description}</p>
                      </div>
                    </div>
                    <div className="mt-3 flex flex-wrap gap-1">
                      <Badge variant="outline" className="text-xs">{t(`tools.categories.${tool.category}` as any)}</Badge>
                      {tool.tags?.slice(0, 2).map((tag) => (
                        <Badge key={tag} variant="outline" className="text-xs text-text-muted">{tag}</Badge>
                      ))}
                    </div>
                    <Button className="mt-auto" size="sm" variant={importedOrExisting ? 'secondary' : 'default'} disabled={importedOrExisting || importing.size > 0} onClick={() => void handleImport(tool)}>
                      {isImporting
                        ? <><LoaderCircle className="mr-1 h-3 w-3 animate-spin" />{t('tools.scan')}</>
                        : importedOrExisting
                          ? <><Check className="mr-1 h-3 w-3" />{installed ? t('tools.installed') : t('tools.imported')}</>
                          : <><Plus className="mr-1 h-3 w-3" />{t('common.import')}</>}
                    </Button>
                  </div>
                )
              })}
            </div>
          </>
        )}
      </DialogContent>
    </Dialog>
  )
}
