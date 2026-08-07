import { useEffect, useMemo, useState } from 'react'
import { AlertTriangle, CheckSquare2, ChevronDown, ChevronRight, FileText, Folder, FolderOpen, LoaderCircle, ScanSearch, Square } from 'lucide-react'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { cn } from '@/lib/utils'
import type { SkillScanCandidate } from '../types'
import { buildSkillScanTree, type SkillScanTreeNode } from '../utils/skillScanTree'

type SkillScanStatus = SkillScanCandidate['status']
type StatusLabels = Record<'new' | 'managed' | 'duplicate', string>

interface SkillScanPreviewDialogProps {
  open: boolean
  title: string
  description: string
  emptyText: string
  candidates: SkillScanCandidate[]
  warnings: string[]
  selectedPaths: string[]
  statusLabels: StatusLabels
  selectAllLabel: string
  clearLabel: string
  cancelLabel: string
  confirmLabel: string
  warningsLabel: string
  busy?: boolean
  onOpenChange: (open: boolean) => void
  onSelectedPathsChange: (paths: string[]) => void
  onConfirm: () => void
}

function filterTree(nodes: SkillScanTreeNode[], query: string): SkillScanTreeNode[] {
  if (!query) return nodes

  return nodes.flatMap((node) => {
    const children = filterTree(node.children, query)
    const candidate = node.candidate
    const searchable = [node.path, candidate?.name, candidate?.description, ...(candidate?.tags ?? [])]
      .filter(Boolean)
      .join(' ')
      .toLowerCase()
    if (searchable.includes(query)) return [{ ...node, children: node.children }]
    return children.length > 0 ? [{ ...node, children }] : []
  })
}

function isSelectable(candidate?: SkillScanCandidate) {
  return candidate?.status === 'new' || candidate?.status === 'managed' || candidate?.status === 'name_conflict'
}

function candidateStatus(candidate: SkillScanCandidate): Exclude<SkillScanStatus, 'name_conflict'> {
  return candidate.status === 'name_conflict' ? 'duplicate' : candidate.status
}

export default function SkillScanPreviewDialog({
  open,
  title,
  description,
  emptyText,
  candidates,
  warnings,
  selectedPaths,
  statusLabels,
  selectAllLabel,
  clearLabel,
  cancelLabel,
  confirmLabel,
  warningsLabel,
  busy = false,
  onOpenChange,
  onSelectedPathsChange,
  onConfirm,
}: SkillScanPreviewDialogProps) {
  const [query, setQuery] = useState('')
  const tree = useMemo(() => buildSkillScanTree(candidates), [candidates])
  const [expandedIds, setExpandedIds] = useState<Set<string>>(() => new Set())
  const normalizedQuery = query.trim().toLowerCase()
  const visibleTree = useMemo(() => filterTree(tree, normalizedQuery), [normalizedQuery, tree])
  const selectablePaths = useMemo(
    () => candidates.filter(isSelectable).map((candidate) => candidate.absolute_path),
    [candidates],
  )
  const allSelected = selectablePaths.length > 0 && selectablePaths.every((path) => selectedPaths.includes(path))

  useEffect(() => {
    setExpandedIds(new Set(tree.map((root) => root.id)))
    setQuery('')
  }, [tree])

  const toggleSelection = (path: string) => {
    onSelectedPathsChange(
      selectedPaths.includes(path)
        ? selectedPaths.filter((selectedPath) => selectedPath !== path)
        : [...selectedPaths, path],
    )
  }

  const toggleExpanded = (nodeId: string) => {
    setExpandedIds((current) => {
      const next = new Set(current)
      if (next.has(nodeId)) next.delete(nodeId)
      else next.add(nodeId)
      return next
    })
  }

  return (
    <Dialog open={open} onOpenChange={(nextOpen) => !busy && onOpenChange(nextOpen)}>
      <DialogContent className="flex max-h-[85vh] max-w-5xl flex-col overflow-hidden p-0">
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

          {candidates.length === 0 ? (
            <div className="flex min-h-64 flex-col items-center justify-center px-6 text-center">
              <div className="mb-3 flex h-12 w-12 items-center justify-center rounded-full bg-bg-hover">
                <ScanSearch className="h-5 w-5 text-text-muted" />
              </div>
              <p className="text-sm text-text-secondary">{emptyText}</p>
            </div>
          ) : (
            <>
              <div className="flex flex-wrap items-center justify-between gap-3 border-b border-border px-6 py-3">
                <p className="text-xs text-text-muted">{selectedPaths.length} / {selectablePaths.length}</p>
                <div className="flex min-w-0 flex-1 items-center justify-end gap-2 sm:max-w-md">
                  <Input
                    value={query}
                    onChange={(event) => setQuery(event.target.value)}
                    placeholder="筛选目录或 Skill"
                    aria-label="筛选目录或 Skill"
                    className="min-w-0"
                  />
                  <Button
                    type="button"
                    variant="ghost"
                    size="sm"
                    className="shrink-0 cursor-pointer"
                    disabled={busy || selectablePaths.length === 0}
                    onClick={() => onSelectedPathsChange(allSelected ? [] : selectablePaths)}
                  >
                    {allSelected ? <CheckSquare2 className="mr-1 h-4 w-4" /> : <Square className="mr-1 h-4 w-4" />}
                    {allSelected ? clearLabel : selectAllLabel}
                  </Button>
                </div>
              </div>

              <div className="min-h-0 flex-1 overflow-y-auto px-4 py-3">
                {visibleTree.length === 0 ? (
                  <p className="px-2 py-4 text-sm text-text-muted">没有匹配的目录或 Skill。</p>
                ) : visibleTree.map((node) => (
                  <SkillScanTreeRow
                    key={node.id}
                    node={node}
                    depth={0}
                    expandedIds={expandedIds}
                    forceExpanded={Boolean(normalizedQuery)}
                    selectedPaths={selectedPaths}
                    statusLabels={statusLabels}
                    busy={busy}
                    onToggleExpanded={toggleExpanded}
                    onToggleSelection={toggleSelection}
                  />
                ))}
              </div>
            </>
          )}
        </div>

        <DialogFooter className="border-t border-border px-6 py-4">
          <Button variant="outline" onClick={() => onOpenChange(false)} disabled={busy}>{cancelLabel}</Button>
          <Button onClick={onConfirm} disabled={selectedPaths.length === 0 || busy}>
            {busy && <LoaderCircle className="mr-1 h-4 w-4 animate-spin" />}
            {confirmLabel} ({selectedPaths.length})
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

interface SkillScanTreeRowProps {
  node: SkillScanTreeNode
  depth: number
  expandedIds: Set<string>
  forceExpanded: boolean
  selectedPaths: string[]
  statusLabels: StatusLabels
  busy: boolean
  onToggleExpanded: (nodeId: string) => void
  onToggleSelection: (path: string) => void
}

function SkillScanTreeRow({
  node,
  depth,
  expandedIds,
  forceExpanded,
  selectedPaths,
  statusLabels,
  busy,
  onToggleExpanded,
  onToggleSelection,
}: SkillScanTreeRowProps) {
  const candidate = node.candidate
  const hasChildren = node.children.length > 0 || candidate !== undefined
  const expanded = forceExpanded || expandedIds.has(node.id)
  const selectable = isSelectable(candidate)
  const selected = candidate ? selectedPaths.includes(candidate.absolute_path) : false
  const status = candidate ? candidateStatus(candidate) : null

  return (
    <div>
      <div
        className={cn(
          'flex min-h-9 items-center gap-1 rounded-md pr-2 hover:bg-bg-hover/70',
          selected && 'bg-brand-primary/5 text-brand-primary',
        )}
        style={{ paddingLeft: `${depth * 18 + 4}px` }}
      >
        {hasChildren ? (
          <button
            type="button"
            onClick={() => onToggleExpanded(node.id)}
            aria-label={`${expanded ? '收起' : '展开'} ${node.path}`}
            aria-expanded={expanded}
            className="flex h-7 w-7 shrink-0 items-center justify-center rounded hover:bg-bg-hover"
          >
            {expanded ? <ChevronDown className="h-4 w-4" /> : <ChevronRight className="h-4 w-4" />}
          </button>
        ) : <span className="w-7 shrink-0" />}
        {candidate ? (
          <input
            type="checkbox"
            className="h-4 w-4 shrink-0 accent-brand-primary"
            checked={selected}
            disabled={!selectable || busy}
            onChange={() => onToggleSelection(candidate.absolute_path)}
            aria-label={`选择 ${candidate.name}`}
          />
        ) : <span className="w-4 shrink-0" />}
        {expanded ? <FolderOpen className="h-4 w-4 shrink-0 text-status-success" /> : <Folder className="h-4 w-4 shrink-0 text-status-success" />}
        <button
          type="button"
          className="min-w-0 flex-1 truncate text-left text-sm font-medium text-text-primary"
          title={node.path}
          onClick={() => hasChildren && onToggleExpanded(node.id)}
        >
          {node.name}
        </button>
        {status && (
          <Badge
            variant={status === 'new' ? 'default' : 'outline'}
            className={cn(status === 'duplicate' && 'border-status-warning/40 text-status-warning')}
          >
            {statusLabels[status]}
          </Badge>
        )}
      </div>

      {expanded && candidate && (
        <div
          className="flex min-h-8 items-center gap-2 rounded-md py-1 text-sm text-text-secondary"
          style={{ paddingLeft: `${(depth + 1) * 18 + 35}px` }}
          title={candidate.absolute_path}
        >
          <FileText className="h-4 w-4 shrink-0 text-brand-primary" />
          <span className="font-mono text-xs">SKILL.md</span>
          {candidate.name !== node.name && <span className="truncate text-xs text-text-muted">{candidate.name}</span>}
        </div>
      )}
      {expanded && node.children.map((child) => (
        <SkillScanTreeRow
          key={child.id}
          node={child}
          depth={depth + 1}
          expandedIds={expandedIds}
          forceExpanded={forceExpanded}
          selectedPaths={selectedPaths}
          statusLabels={statusLabels}
          busy={busy}
          onToggleExpanded={onToggleExpanded}
          onToggleSelection={onToggleSelection}
        />
      ))}
    </div>
  )
}
