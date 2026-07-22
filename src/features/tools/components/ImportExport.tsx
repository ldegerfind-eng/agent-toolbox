import type { Tool } from '../types'
import { useTranslation } from 'react-i18next'
import {
  Dialog,
  DialogContent,
  DialogHeader,
  DialogTitle,
  DialogFooter,
} from '@/components/ui/dialog'
import { Button } from '@/components/ui/button'
import { Download } from 'lucide-react'
import { toast } from 'sonner'
import * as api from '../services/toolsApi'
import { useToolsStore } from '../stores/toolsStore'
import JsonImportPreviewDialog from '@/features/discovery/components/JsonImportPreviewDialog'

export function ExportDialog({
  open,
  onClose,
  tools,
}: {
  open: boolean
  onClose: () => void
  tools: Tool[]
}) {
  const { t } = useTranslation()

  const handleExport = async () => {
    if (tools.length === 0) {
      toast.error(t('tools.export_no_tools'))
      return
    }
    try {
      const json = await api.exportToolPreset(tools.map((t) => t.id))
      const blob = new Blob([json], { type: 'application/json' })
      const url = URL.createObjectURL(blob)
      const a = document.createElement('a')
      a.href = url
      a.download = 'agent-toolbox-preset.json'
      a.click()
      URL.revokeObjectURL(url)
      toast.success(t('tools.toast_exported'))
      onClose()
    } catch (e) {
      toast.error(t('tools.toast_export_failed', { error: String(e) }))
    }
  }

  return (
    <Dialog open={open} onOpenChange={onClose}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{t('tools.export')}</DialogTitle>
        </DialogHeader>
        <p className="text-sm text-text-secondary">
          {t('tools.export_confirm', { count: tools.length })}
        </p>
        <ul className="max-h-40 space-y-1 overflow-auto text-sm">
          {tools.map((t) => (
            <li key={t.id} className="text-text-primary">{t.name}</li>
          ))}
        </ul>
        <DialogFooter>
          <Button variant="outline" onClick={onClose}>{t('common.cancel')}</Button>
          <Button onClick={handleExport}>
            <Download className="mr-1 h-4 w-4" />
            {t('common.export')}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

export function ImportDialog({
  open,
  onClose,
}: {
  open: boolean
  onClose: () => void
}) {
  const { t, i18n } = useTranslation()
  const { addTool } = useToolsStore()
  const isZh = i18n.language.toLowerCase().startsWith('zh')

  return <JsonImportPreviewDialog
    open={open}
    title={t('tools.import')}
    description={isZh ? '选择 JSON 文件后先检查内容，再选择要导入的工具。确认时整批提交，失败会全部回滚。' : 'Choose a JSON file to review its contents before importing. The selected batch is committed atomically.'}
    emptyText={isZh ? '文件中没有可导入的工具' : 'No importable tools in this file'}
    preview={api.previewToolImport}
    commit={api.importToolPreset}
    onImported={(tools) => {
      tools.forEach(addTool)
      toast.success(t('tools.toast_imported', { count: tools.length }))
    }}
    onOpenChange={(nextOpen) => { if (!nextOpen) onClose() }}
  />
}
