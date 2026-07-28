import { AlertTriangle, CheckCircle2, FileSearch } from 'lucide-react'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import type { ArtifactScanResult } from '../types'
import type { ArtifactCopy } from '../copy'

interface Props {
  result: ArtifactScanResult | null
  selectedIndices: number[]
  copy: ArtifactCopy
  busy: boolean
  onSelectedIndicesChange: (indices: number[]) => void
  onClose: () => void
  onAdopt: () => void
}

export default function ArtifactPreviewDialog({
  result,
  selectedIndices,
  copy,
  busy,
  onSelectedIndicesChange,
  onClose,
  onAdopt,
}: Props) {
  const adoptableIndices = (result?.candidates ?? [])
    .map((candidate, index) => candidate.adoptable ? index : -1)
    .filter((index) => index >= 0)

  return (
    <Dialog open={result !== null} onOpenChange={(open) => { if (!open) onClose() }}>
      <DialogContent className="max-h-[90vh] max-w-4xl overflow-hidden p-0">
        <DialogHeader className="border-b border-border px-6 py-5">
          <DialogTitle className="flex items-center gap-2">
            <FileSearch className="h-5 w-5 text-brand-primary" aria-hidden="true" />
            {copy.previewTitle}
          </DialogTitle>
          <DialogDescription>{copy.previewBody}</DialogDescription>
        </DialogHeader>
        <div className="flex flex-wrap items-center gap-2 border-b border-border px-6 py-3 text-sm">
          <Badge variant="outline" className={result?.complete ? 'border-status-success/40 text-status-success' : 'border-status-warning/40 text-status-warning'}>
            {result?.complete ? <CheckCircle2 className="mr-1 h-3.5 w-3.5" /> : <AlertTriangle className="mr-1 h-3.5 w-3.5" />}
            {result?.complete ? copy.complete : copy.incomplete}
          </Badge>
          <span className="text-text-muted">{result?.checkedEntries ?? 0} entries · {result?.candidates.length ?? 0} candidates</span>
          <div className="ml-auto flex gap-2">
            <Button type="button" variant="ghost" size="sm" onClick={() => onSelectedIndicesChange(adoptableIndices)}>{copy.selectAll}</Button>
            <Button type="button" variant="ghost" size="sm" onClick={() => onSelectedIndicesChange([])}>{copy.clear}</Button>
          </div>
        </div>
        <div className="max-h-[50vh] overflow-y-auto px-6 py-2">
          {(result?.warnings.length ?? 0) > 0 && (
            <div className="mb-3 rounded-md border border-status-warning/30 bg-status-warning/10 p-3 text-sm text-text-secondary">
              <p className="mb-1 font-medium text-status-warning">{copy.warnings}</p>
              <ul className="list-disc space-y-1 pl-5">
                {result?.warnings.map((warning, index) => <li key={`${warning.code}-${index}`}>{warning.message}</li>)}
              </ul>
            </div>
          )}
          {(result?.candidates.length ?? 0) === 0 ? (
            <div className="py-12 text-center text-sm text-text-muted">{copy.emptyBody}</div>
          ) : (
            <div className="divide-y divide-border">
              {result?.candidates.map((candidate, index) => (
                <label key={`${candidate.scanRootId}-${candidate.path}`} className="flex min-h-16 cursor-pointer items-center gap-3 py-3">
                  <input
                    type="checkbox"
                    checked={selectedIndices.includes(index)}
                    disabled={!candidate.adoptable || busy}
                    aria-label={`Select ${candidate.name}`}
                    onChange={(event) => onSelectedIndicesChange(event.target.checked
                      ? [...selectedIndices, index]
                      : selectedIndices.filter((value) => value !== index))}
                  />
                  <div className="min-w-0 flex-1">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="font-medium text-text-primary">{candidate.name}</span>
                      <Badge variant="outline">{candidate.category}</Badge>
                      <Badge variant="outline">{candidate.source}</Badge>
                      {candidate.alreadyExists && <Badge variant="outline" className="text-text-muted">{copy.alreadyManaged}</Badge>}
                      {candidate.duplicate && <Badge variant="outline" className="text-status-warning">{copy.duplicate}</Badge>}
                    </div>
                    <p className="mt-1 truncate font-mono text-xs text-text-muted" title={candidate.path}>{candidate.path}</p>
                  </div>
                  <span className="shrink-0 text-xs tabular-nums text-text-muted">{formatBytes(candidate.sizeBytes)}</span>
                </label>
              ))}
            </div>
          )}
        </div>
        <DialogFooter className="border-t border-border px-6 py-4">
          <Button type="button" variant="outline" onClick={onClose} disabled={busy}>{copy.cancel}</Button>
          <Button type="button" onClick={onAdopt} disabled={busy || selectedIndices.length === 0}>
            {copy.adopt} · {selectedIndices.length}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

function formatBytes(bytes: number) {
  if (bytes < 1024) return `${bytes} B`
  if (bytes < 1024 ** 2) return `${(bytes / 1024).toFixed(1)} KB`
  if (bytes < 1024 ** 3) return `${(bytes / 1024 ** 2).toFixed(1)} MB`
  return `${(bytes / 1024 ** 3).toFixed(1)} GB`
}
