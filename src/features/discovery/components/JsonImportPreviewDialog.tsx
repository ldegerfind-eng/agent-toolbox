import { useEffect, useRef, useState, type ChangeEvent } from 'react'
import { FileJson2, LoaderCircle, Upload } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import { toast } from 'sonner'
import { Button } from '@/components/ui/button'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import DiscoveryPreviewDialog from './DiscoveryPreviewDialog'
import { getDiscoveryCopy } from '../copy'
import type { JsonImportPreviewResult } from '../types'

interface JsonImportPreviewDialogProps<T> {
  open: boolean
  title: string
  description: string
  emptyText: string
  preview: (json: string) => Promise<JsonImportPreviewResult>
  commit: (json: string, selectedIndices: number[]) => Promise<T[]>
  onImported: (items: T[]) => void
  onOpenChange: (open: boolean) => void
}

export default function JsonImportPreviewDialog<T>({
  open,
  title,
  description,
  emptyText,
  preview,
  commit,
  onImported,
  onOpenChange,
}: JsonImportPreviewDialogProps<T>) {
  const { t, i18n } = useTranslation()
  const copy = getDiscoveryCopy(i18n.language)
  const [json, setJson] = useState<string | null>(null)
  const [fileName, setFileName] = useState('')
  const [result, setResult] = useState<JsonImportPreviewResult | null>(null)
  const [selectedKeys, setSelectedKeys] = useState<string[]>([])
  const [busy, setBusy] = useState(false)
  const fileInputRef = useRef<HTMLInputElement>(null)

  useEffect(() => {
    if (!open) {
      setJson(null)
      setFileName('')
      setResult(null)
      setSelectedKeys([])
      setBusy(false)
    }
  }, [open])

  const handleFileChange = async (event: ChangeEvent<HTMLInputElement>) => {
    const file = event.target.files?.[0]
    if (!file) return
    setBusy(true)
    try {
      const content = await file.text()
      const nextResult = await preview(content)
      setJson(content)
      setFileName(file.name)
      setResult(nextResult)
      setSelectedKeys(nextResult.items.filter((item) => item.status === 'new' || item.status === 'update').map((item) => item.key))
    } catch (error) {
      toast.error(String(error))
    } finally {
      setBusy(false)
      event.target.value = ''
    }
  }

  const confirmImport = async () => {
    if (!json || selectedKeys.length === 0) return
    setBusy(true)
    try {
      const imported = await commit(json, selectedKeys.map((key) => Number.parseInt(key, 10)))
      onImported(imported)
      onOpenChange(false)
    } catch (error) {
      toast.error(String(error))
    } finally {
      setBusy(false)
    }
  }

  if (result) {
    return (
      <DiscoveryPreviewDialog
        open={open}
        title={title}
        description={`${description}${fileName ? ` · ${fileName}` : ''}`}
        emptyText={emptyText}
        items={result.items}
        warnings={result.warnings}
        selectedKeys={selectedKeys}
        statusLabels={copy.status}
        selectAllLabel={copy.selectAll}
        clearLabel={copy.clear}
        cancelLabel={copy.cancel}
        confirmLabel={copy.import}
        warningsLabel={copy.warnings}
        busy={busy}
        onOpenChange={onOpenChange}
        onSelectedKeysChange={setSelectedKeys}
        onConfirm={() => void confirmImport()}
      />
    )
  }

  return (
    <Dialog open={open} onOpenChange={(nextOpen) => !busy && onOpenChange(nextOpen)}>
      <DialogContent>
        <input
          ref={fileInputRef}
          type="file"
          accept=".json,application/json"
          className="sr-only"
          aria-label={t('common.select_file')}
          onChange={(event) => void handleFileChange(event)}
        />
        <DialogHeader>
          <DialogTitle className="flex items-center gap-2">
            <FileJson2 className="h-5 w-5 text-brand-primary" />
            {title}
          </DialogTitle>
          <DialogDescription className="leading-6 text-text-secondary">{description}</DialogDescription>
        </DialogHeader>
        <DialogFooter>
          <Button variant="outline" onClick={() => onOpenChange(false)} disabled={busy}>{t('common.cancel')}</Button>
          <Button onClick={() => fileInputRef.current?.click()} disabled={busy}>
            {busy ? <LoaderCircle className="mr-1 h-4 w-4 animate-spin" /> : <Upload className="mr-1 h-4 w-4" />}
            {t('common.select_file')}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
