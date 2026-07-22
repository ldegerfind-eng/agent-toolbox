import { AlertTriangle, CheckSquare2, LoaderCircle, ScanSearch, Square } from 'lucide-react'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { cn } from '@/lib/utils'

export type DiscoveryStatus = 'new' | 'update' | 'managed' | 'duplicate' | 'invalid'

export interface DiscoveryPreviewItem {
  key: string
  name: string
  description?: string
  source: string
  preview?: string
  status: DiscoveryStatus
  message?: string
  tags?: string[]
}

interface DiscoveryPreviewDialogProps {
  open: boolean
  title: string
  description: string
  emptyText: string
  items: DiscoveryPreviewItem[]
  warnings?: string[]
  selectedKeys: string[]
  statusLabels: Record<DiscoveryStatus, string>
  selectAllLabel: string
  clearLabel: string
  cancelLabel: string
  confirmLabel: string
  warningsLabel: string
  busy?: boolean
  onOpenChange: (open: boolean) => void
  onSelectedKeysChange: (keys: string[]) => void
  onConfirm: () => void
}

const SELECTABLE_STATUSES = new Set<DiscoveryStatus>(['new', 'update'])

export default function DiscoveryPreviewDialog({
  open,
  title,
  description,
  emptyText,
  items,
  warnings = [],
  selectedKeys,
  statusLabels,
  selectAllLabel,
  clearLabel,
  cancelLabel,
  confirmLabel,
  warningsLabel,
  busy = false,
  onOpenChange,
  onSelectedKeysChange,
  onConfirm,
}: DiscoveryPreviewDialogProps) {
  const selectableKeys = items.filter((item) => SELECTABLE_STATUSES.has(item.status)).map((item) => item.key)
  const allSelected = selectableKeys.length > 0 && selectableKeys.every((key) => selectedKeys.includes(key))

  const toggleItem = (key: string) => {
    onSelectedKeysChange(
      selectedKeys.includes(key)
        ? selectedKeys.filter((selectedKey) => selectedKey !== key)
        : [...selectedKeys, key],
    )
  }

  return (
    <Dialog open={open} onOpenChange={(nextOpen) => !busy && onOpenChange(nextOpen)}>
      <DialogContent className="flex max-h-[85vh] max-w-4xl flex-col overflow-hidden p-0">
        <DialogHeader className="border-b border-border px-6 py-5">
          <DialogTitle className="flex items-center gap-2">
            <ScanSearch className="h-5 w-5 text-brand-primary" />
            {title}
          </DialogTitle>
          <DialogDescription className="pr-8 leading-6 text-text-secondary">{description}</DialogDescription>
        </DialogHeader>

        <div className="flex min-h-0 flex-1 flex-col">
          {warnings.length > 0 && (
            <div className="mx-6 mt-4 max-h-32 overflow-y-auto rounded-lg border border-status-warning/30 bg-status-warning/10 p-3" role="status">
              <div className="mb-1 flex items-center gap-2 text-sm font-medium text-status-warning">
                <AlertTriangle className="h-4 w-4" />
                {warningsLabel} ({warnings.length})
              </div>
              <div className="space-y-1 text-xs leading-5 text-text-secondary">
                {warnings.map((warning) => <p key={warning}>{warning}</p>)}
              </div>
            </div>
          )}

          {items.length === 0 ? (
            <div className="flex min-h-64 flex-col items-center justify-center px-6 text-center">
              <div className="mb-3 flex h-12 w-12 items-center justify-center rounded-full bg-bg-hover">
                <ScanSearch className="h-5 w-5 text-text-muted" />
              </div>
              <p className="text-sm text-text-secondary">{emptyText}</p>
            </div>
          ) : (
            <>
              <div className="flex items-center justify-between border-b border-border px-6 py-3">
                <p className="text-xs text-text-muted">
                  {selectedKeys.length} / {selectableKeys.length}
                </p>
                <Button
                  type="button"
                  variant="ghost"
                  size="sm"
                  className="cursor-pointer"
                  disabled={busy || selectableKeys.length === 0}
                  onClick={() => onSelectedKeysChange(allSelected ? [] : selectableKeys)}
                >
                  {allSelected ? <CheckSquare2 className="mr-1 h-4 w-4" /> : <Square className="mr-1 h-4 w-4" />}
                  {allSelected ? clearLabel : selectAllLabel}
                </Button>
              </div>

              <div className="min-h-0 flex-1 overflow-y-auto px-6 py-4">
                <div className="space-y-2">
                  {items.map((item) => {
                    const selectable = SELECTABLE_STATUSES.has(item.status)
                    const selected = selectedKeys.includes(item.key)
                    return (
                      <label
                        key={item.key}
                        className={cn(
                          'flex min-h-16 gap-3 rounded-lg border border-border p-3 transition-colors duration-200',
                          selectable && 'cursor-pointer hover:border-brand-primary/40 hover:bg-bg-hover/60',
                          selected && 'border-brand-primary/50 bg-brand-primary/5',
                          !selectable && 'cursor-not-allowed bg-bg-hover/30 opacity-75',
                        )}
                      >
                        <input
                          type="checkbox"
                          className="mt-1 h-4 w-4 shrink-0 accent-brand-primary focus-visible:ring-2 focus-visible:ring-brand-primary"
                          checked={selected}
                          disabled={!selectable || busy}
                          onChange={() => toggleItem(item.key)}
                          aria-label={`${item.name}: ${statusLabels[item.status]}`}
                        />
                        <div className="min-w-0 flex-1">
                          <div className="flex flex-wrap items-center gap-2">
                            <span className="font-medium text-text-primary">{item.name}</span>
                            <Badge
                              variant={item.status === 'new' ? 'default' : item.status === 'update' ? 'secondary' : 'outline'}
                              className={cn(item.status === 'duplicate' && 'border-status-warning/40 text-status-warning')}
                            >
                              {statusLabels[item.status]}
                            </Badge>
                            {item.tags?.slice(0, 3).map((tag) => <Badge key={tag} variant="outline">{tag}</Badge>)}
                          </div>
                          {item.description && <p className="mt-1 text-sm leading-5 text-text-secondary">{item.description}</p>}
                          {item.preview && <p className="mt-1 truncate font-mono text-xs text-text-secondary">{item.preview}</p>}
                          <p className="mt-1 break-all text-xs text-text-muted">{item.source}</p>
                          {item.message && <p className="mt-1 text-xs text-status-warning">{item.message}</p>}
                        </div>
                      </label>
                    )
                  })}
                </div>
              </div>
            </>
          )}
        </div>

        <DialogFooter className="border-t border-border px-6 py-4">
          <Button variant="outline" onClick={() => onOpenChange(false)} disabled={busy}>{cancelLabel}</Button>
          <Button onClick={onConfirm} disabled={selectedKeys.length === 0 || busy}>
            {busy && <LoaderCircle className="mr-1 h-4 w-4 animate-spin" />}
            {confirmLabel} ({selectedKeys.length})
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
