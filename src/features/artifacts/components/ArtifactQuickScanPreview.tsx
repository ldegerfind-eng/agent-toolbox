import { AlertTriangle, CheckCircle2 } from 'lucide-react'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import type { ArtifactCopy } from '../copy'
import type { ArtifactIncrementalScanResult } from '../types'

export default function ArtifactQuickScanPreview({
  result,
  selectedIndices,
  busy,
  copy,
  onSelectedIndicesChange,
  onClose,
  onAdopt,
}: {
  result: ArtifactIncrementalScanResult | null
  selectedIndices: number[]
  busy: boolean
  copy: ArtifactCopy
  onSelectedIndicesChange: (indices: number[]) => void
  onClose: () => void
  onAdopt: () => void
}) {
  const actionable = (result?.candidates ?? [])
    .map((change, index) => change.kind !== 'existing' && change.candidate.adoptable ? index : -1)
    .filter((index) => index >= 0)
  const actionableSet = new Set(actionable)
  const safeSelectedIndices = [...new Set(selectedIndices)]
    .filter((index) => actionableSet.has(index))
  const selectionNeedsFiltering = safeSelectedIndices.length !== selectedIndices.length

  const adoptSafeSelection = () => {
    if (safeSelectedIndices.length === 0) return
    if (selectionNeedsFiltering) {
      onSelectedIndicesChange(safeSelectedIndices)
      return
    }
    onAdopt()
  }

  return (
    <Dialog open={result !== null} onOpenChange={(open) => { if (!open) onClose() }}>
      <DialogContent className="max-h-[90vh] max-w-4xl overflow-hidden p-0">
        <DialogHeader className="border-b border-border px-6 py-5">
          <DialogTitle>{copy.quickScanResultTitle}</DialogTitle>
          <DialogDescription>{copy.quickScanResultBody}</DialogDescription>
        </DialogHeader>
        <div className="flex flex-wrap items-center gap-2 border-b border-border px-6 py-3 text-sm">
          {result?.cancelled && (
            <Badge variant="outline" className="text-status-warning">
              <AlertTriangle className="mr-1 h-4 w-4" />{copy.scanCancelled}
            </Badge>
          )}
          <Badge variant="outline" className={result?.complete ? 'text-status-success' : 'text-status-warning'}>
            {result?.complete ? <CheckCircle2 className="mr-1 h-4 w-4" /> : <AlertTriangle className="mr-1 h-4 w-4" />}
            {result?.complete ? copy.fullResult : copy.partialResult}
          </Badge>
          <span className="text-text-muted">
            {copy.quickScanSummary(result?.checkedEntries ?? 0, result?.candidates.length ?? 0, result?.missingIds.length ?? 0)}
          </span>
          <Button variant="ghost" size="sm" className="ml-auto" onClick={() => onSelectedIndicesChange(actionable)}>{copy.selectAdoptable}</Button>
        </div>
        <div className="max-h-[52vh] overflow-y-auto px-6 py-2">
          {(result?.warnings.length ?? 0) > 0 && <div className="my-2 rounded-md bg-status-warning/10 p-3 text-sm text-text-secondary">{result?.warnings.map((warning) => warning.message).join('；')}</div>}
          {result && result.candidates.length === 0 && (
            <div className="my-8 rounded-md border border-dashed border-border px-4 py-8 text-center text-sm text-text-muted">
              {copy.noQuickScanCandidates}
            </div>
          )}
          {result?.candidates.map((change, index) => {
            const adoptable = actionableSet.has(index)
            return (
              <label key={`${change.candidate.scanRootId}-${change.candidate.path}`} className="flex min-h-16 items-center gap-3 border-b border-border py-3">
                <input
                  type="checkbox"
                  aria-label={copy.selectCandidate(change.candidate.name)}
                  disabled={!adoptable || busy}
                  checked={adoptable && safeSelectedIndices.includes(index)}
                  onChange={(event) => onSelectedIndicesChange(event.target.checked
                    ? [...safeSelectedIndices, index]
                    : safeSelectedIndices.filter((value) => value !== index))}
                />
                <div className="min-w-0 flex-1">
                  <p className="font-medium text-text-primary">{change.candidate.name}</p>
                  <p className="truncate font-mono text-xs text-text-muted">{change.candidate.path}</p>
                  {change.kind === 'changed' && (
                    <dl className="mt-2 grid gap-1 text-xs text-text-secondary sm:grid-cols-3">
                      <div><dt className="text-text-muted">{copy.size}</dt><dd>{change.previousSizeBytes ?? copy.unknown} B → {change.candidate.sizeBytes} B</dd></div>
                      <div><dt className="text-text-muted">{copy.extension}</dt><dd>{change.previousExtension ?? copy.unknown} → {change.candidate.extension}</dd></div>
                      <div><dt className="text-text-muted">{copy.modifiedTime}</dt><dd>{change.previousModifiedAt ?? copy.unknown} → {change.candidate.modifiedAt}</dd></div>
                    </dl>
                  )}
                </div>
                <Badge variant="outline">{change.kind === 'added' ? copy.added : change.kind === 'changed' ? copy.changed : copy.existing}</Badge>
              </label>
            )
          })}
        </div>
        <DialogFooter className="border-t border-border px-6 py-4">
          <Button variant="outline" onClick={onClose} disabled={busy}>{copy.discardPreview}</Button>
          <Button onClick={adoptSafeSelection} disabled={busy || safeSelectedIndices.length === 0}>{copy.adoptSelectedCount(safeSelectedIndices.length)}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
