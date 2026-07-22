import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { listen } from '@tauri-apps/api/event'
import {
  Dialog,
  DialogContent,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'

interface InstallDialogProps {
  open: boolean
  toolId: string
  onClose: () => void
}

export default function InstallDialog({ open, toolId, onClose }: InstallDialogProps) {
  const { t } = useTranslation()
  const [percent, setPercent] = useState(0)
  const [message, setMessage] = useState(t('tools.installing'))

  useEffect(() => {
    if (!open) return
    const cancel = listen<{ tool_id: string; percent: number; message: string }>(
      'tool-install-progress',
      ({ payload }) => {
        if (payload.tool_id === toolId) {
          setPercent(payload.percent)
          setMessage(payload.message)
        }
      },
    )
    return () => {
      cancel.then((unlisten) => unlisten())
    }
  }, [open, toolId])

  return (
    <Dialog open={open} onOpenChange={onClose}>
      <DialogContent className="sm:max-w-sm">
        <DialogHeader>
          <DialogTitle>{t('tools.installing')}</DialogTitle>
        </DialogHeader>
        <div className="space-y-3">
          <div className="h-2 w-full overflow-hidden rounded-full bg-bg-hover">
            <div
              className="h-full rounded-full bg-brand-primary transition-all duration-500"
              style={{ width: `${percent}%` }}
            />
          </div>
          <p className="text-center text-sm text-text-secondary">{message}</p>
        </div>
      </DialogContent>
    </Dialog>
  )
}
