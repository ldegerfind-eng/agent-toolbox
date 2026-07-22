import { FolderSearch, LoaderCircle, X } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import type { ScanProgress } from '../hooks/useScanProgress'

interface ScanProgressDialogProps {
  progress: ScanProgress | null
  cancelling: boolean
  title: string
  scanningLabel: string
  cancellingLabel: string
  cancelLabel: string
  onCancel: () => void
}

export default function ScanProgressDialog({
  progress,
  cancelling,
  title,
  scanningLabel,
  cancellingLabel,
  cancelLabel,
  onCancel,
}: ScanProgressDialogProps) {
  return (
    <Dialog open={progress !== null}>
      <DialogContent showCloseButton={false} className="max-w-xl" onEscapeKeyDown={(event) => event.preventDefault()} onPointerDownOutside={(event) => event.preventDefault()}>
        <DialogHeader>
          <DialogTitle className="flex items-center gap-2">
            <FolderSearch className="h-5 w-5 text-brand-primary" />
            {title}
          </DialogTitle>
          <DialogDescription aria-live="polite">
            {cancelling ? cancellingLabel : scanningLabel} · {progress?.scanned ?? 0}
          </DialogDescription>
        </DialogHeader>
        <div className="space-y-3" role="status" aria-live="polite">
          <div className="h-2 overflow-hidden rounded-full bg-bg-hover">
            <div className="h-full w-1/3 animate-pulse rounded-full bg-brand-primary motion-reduce:animate-none" />
          </div>
          <p className="min-h-10 break-all rounded-md bg-bg-hover/60 px-3 py-2 font-mono text-xs leading-5 text-text-secondary">
            {progress?.currentPath || '…'}
          </p>
        </div>
        <DialogFooter>
          <Button variant="outline" onClick={onCancel} disabled={cancelling} className="cursor-pointer">
            {cancelling ? <LoaderCircle className="mr-1 h-4 w-4 animate-spin" /> : <X className="mr-1 h-4 w-4" />}
            {cancelLabel}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
