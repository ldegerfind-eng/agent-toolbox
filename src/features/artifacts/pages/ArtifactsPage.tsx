import { useCallback, useEffect, useMemo, useState, type ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import {
  Archive,
  Clipboard,
  Code2,
  Database,
  ExternalLink,
  Eye,
  FileImage,
  FileText,
  FolderCog,
  FolderOpen,
  FolderSearch,
  HeartPulse,
  Library,
  RefreshCw,
  Search,
  ShieldCheck,
  Trash2,
} from 'lucide-react'
import { toast } from 'sonner'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { Skeleton } from '@/components/ui/skeleton'
import ScanProgressDialog from '@/features/discovery/components/ScanProgressDialog'
import { useScanProgress } from '@/features/discovery/hooks/useScanProgress'
import { cn } from '@/lib/utils'
import ArtifactPreviewDialog from '../components/ArtifactPreviewDialog'
import ArtifactDetail from '../components/ArtifactDetail'
import ArtifactProjectDialog from '../components/ArtifactProjectDialog'
import ArtifactProjectSidebar, { type ProjectSelection } from '../components/ArtifactProjectSidebar'
import ArtifactQuickScanPreview from '../components/ArtifactQuickScanPreview'
import ArtifactRootsDialog from '../components/ArtifactRootsDialog'
import { getArtifactCopy } from '../copy'
import * as api from '../services/artifactsApi'
import { useArtifactsStore } from '../stores/artifactsStore'
import { useArtifactPreview } from '../useArtifactPreview'
import type {
  Artifact,
  ArtifactCategory,
  ArtifactPreferences,
  ArtifactProject,
  ArtifactIncrementalScanResult,
  ArtifactScanResult,
  ArtifactStatus,
} from '../types'

const emptyPreferences: ArtifactPreferences = { roots: [] }

export default function ArtifactsPage() {
  const { i18n } = useTranslation()
  const copy = getArtifactCopy(i18n.language)
  const desktopAvailable = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window
  const { artifacts, total, sources, projects, query, loading, error, setQuery, loadArtifacts, loadProjects } = useArtifactsStore()
  const scanProgress = useScanProgress('artifacts')
  const { state: previewState, load: loadPreviewRequest, invalidate: invalidatePreview } = useArtifactPreview()
  const [preferences, setPreferences] = useState<ArtifactPreferences>(emptyPreferences)
  const [preferencesLoading, setPreferencesLoading] = useState(true)
  const [rootsOpen, setRootsOpen] = useState(false)
  const [scanResult, setScanResult] = useState<ArtifactScanResult | null>(null)
  const [selectedIndices, setSelectedIndices] = useState<number[]>([])
  const [busy, setBusy] = useState(false)
  const [refreshing, setRefreshing] = useState(false)
  const [removeTarget, setRemoveTarget] = useState<Artifact | null>(null)
  const [projectDialogOpen, setProjectDialogOpen] = useState(false)
  const [editingProject, setEditingProject] = useState<ArtifactProject | null>(null)
  const [deleteProjectTarget, setDeleteProjectTarget] = useState<ArtifactProject | null>(null)
  const [deleteProjectImpact, setDeleteProjectImpact] = useState<{ rootCount: number; artifactCount: number } | null>(null)
  const [detailArtifact, setDetailArtifact] = useState<Artifact | null>(null)
  const [incrementalResult, setIncrementalResult] = useState<ArtifactIncrementalScanResult | null>(null)
  const [incrementalSelected, setIncrementalSelected] = useState<number[]>([])
  const selectedProject: ProjectSelection = query.unclassifiedOnly
    ? 'unclassified'
    : query.projectId ?? 'all'

  useEffect(() => {
    let mounted = true
    void api.getArtifactPreferences()
      .then((value) => { if (mounted) setPreferences(value) })
      .catch(() => undefined)
      .finally(() => { if (mounted) setPreferencesLoading(false) })
    return () => { mounted = false }
  }, [])

  useEffect(() => { void loadProjects() }, [loadProjects])

  useEffect(() => {
    void loadArtifacts()
  }, [
    loadArtifacts,
    query.page,
    query.pageSize,
    query.search,
    query.sortBy,
    query.sortDirection,
    query.categories,
    query.sources,
    query.statuses,
    query.projectId,
    query.unclassifiedOnly,
    query.tags,
    query.favoriteOnly,
    query.view,
  ])

  const enabledRoots = preferences.roots.filter((root) => root.enabled)
  const unhealthyCount = artifacts.filter((artifact) => artifact.status !== 'healthy').length
  const totalPages = Math.max(1, Math.ceil(total / query.pageSize))
  const summary = useMemo(() => [
    { label: copy.manageRoots, value: enabledRoots.length, icon: FolderSearch },
    { label: copy.title, value: total, icon: Library },
    { label: copy.refresh, value: unhealthyCount, icon: ShieldCheck },
  ], [copy, enabledRoots.length, total, unhealthyCount])

  const saveRoots = async (roots: Parameters<typeof api.saveArtifactPreferences>[0]) => {
    setBusy(true)
    try {
      const saved = await api.saveArtifactPreferences(roots)
      setPreferences(saved)
      setRootsOpen(false)
      toast.success(copy.saveRoots)
    } catch (saveError) {
      toast.error(String(saveError))
    } finally {
      setBusy(false)
    }
  }

  const startScan = async () => {
    if (!desktopAvailable) {
      toast.error(copy.desktopUnavailable)
      return
    }
    if (enabledRoots.length === 0) {
      setRootsOpen(true)
      return
    }
    setBusy(true)
    const scanId = scanProgress.begin()
    try {
      const result = await api.scanArtifacts(scanId, enabledRoots.map((root) => root.id))
      setScanResult(result)
      setSelectedIndices(result.candidates
        .map((candidate, index) => candidate.adoptable ? index : -1)
        .filter((index) => index >= 0))
    } catch (scanError) {
      if (!String(scanError).toLowerCase().includes('cancel')) toast.error(String(scanError))
    } finally {
      scanProgress.finish()
      setBusy(false)
    }
  }

  const selectProject = (selection: ProjectSelection) => {
    setQuery({
      projectId: selection !== 'all' && selection !== 'unclassified' ? selection : undefined,
      unclassifiedOnly: selection === 'unclassified',
    })
  }

  const saveProject = async (input: Parameters<typeof api.createArtifactProject>[0]) => {
    setBusy(true)
    try {
      if (editingProject) await api.updateArtifactProject(editingProject.id, input)
      else await api.createArtifactProject(input)
      await loadProjects()
      setProjectDialogOpen(false)
      setEditingProject(null)
      toast.success(copy.projectSaved)
    } catch (projectError) {
      toast.error(String(projectError))
    } finally {
      setBusy(false)
    }
  }

  const openDeleteProjectDialog = (project: ArtifactProject) => {
    setDeleteProjectTarget(project)
    setDeleteProjectImpact(null)
    void api.listArtifactProjects()
      .then((result) => {
        const latest = result.items.find((item) => item.id === project.id)
        if (latest) {
          setDeleteProjectImpact({ rootCount: latest.rootCount, artifactCount: latest.artifactCount })
        }
      })
      .catch(() => undefined)
  }

  const closeDeleteProjectDialog = () => {
    setDeleteProjectTarget(null)
    setDeleteProjectImpact(null)
  }

  const deleteProject = async () => {
    if (!deleteProjectTarget) return
    setBusy(true)
    try {
      await api.deleteArtifactProject(deleteProjectTarget.id)
      if (selectedProject === deleteProjectTarget.id) selectProject('unclassified')
      closeDeleteProjectDialog()
      await Promise.all([loadProjects(), loadArtifacts()])
      const latest = await api.getArtifactPreferences()
      setPreferences(latest)
      toast.success(copy.projectDeleted)
    } catch (projectError) {
      toast.error(String(projectError))
    } finally {
      setBusy(false)
    }
  }

  const startQuickScan = async () => {
    if (!desktopAvailable || enabledRoots.length === 0) return
    const rootIds = enabledRoots
      .filter((root) => selectedProject === 'all'
        || (selectedProject === 'unclassified' ? !root.projectId : root.projectId === selectedProject))
      .map((root) => root.id)
    if (rootIds.length === 0) {
      toast.error(copy.noEnabledProjectRoots)
      return
    }
    setBusy(true)
    const scanId = scanProgress.begin()
    try {
      const result = await api.scanArtifactsIncremental(scanId, rootIds)
      setIncrementalResult(result)
      setIncrementalSelected(result.candidates
        .map((change, index) => change.kind !== 'existing' && change.candidate.adoptable ? index : -1)
        .filter((index) => index >= 0))
      await loadArtifacts()
    } catch (scanError) {
      if (!String(scanError).toLowerCase().includes('cancel')) toast.error(String(scanError))
    } finally {
      scanProgress.finish()
      setBusy(false)
    }
  }

  const adoptChanges = async () => {
    if (!incrementalResult || incrementalSelected.length === 0) return
    setBusy(true)
    try {
      const adopted = await api.adoptArtifactChanges(incrementalResult.candidates, incrementalSelected)
      const updatedDetail = detailArtifact ? adopted.find((artifact) => artifact.id === detailArtifact.id) : undefined
      if (updatedDetail) {
        invalidatePreview()
        setDetailArtifact(updatedDetail)
      }
      setIncrementalResult(null)
      setIncrementalSelected([])
      await loadArtifacts()
      toast.success(copy.changesAdopted)
    } catch (adoptError) {
      toast.error(String(adoptError))
    } finally {
      setBusy(false)
    }
  }

  const saveMetadata = async (metadata: Parameters<typeof api.updateArtifactMetadata>[1]) => {
    if (!detailArtifact) return
    setBusy(true)
    try {
      const updated = await api.updateArtifactMetadata(detailArtifact.id, metadata)
      setDetailArtifact(updated)
      await loadArtifacts()
      toast.success(copy.metadataSaved)
    } catch (metadataError) {
      toast.error(String(metadataError))
    } finally {
      setBusy(false)
    }
  }

  const loadPreview = useCallback(() => {
    if (!detailArtifact || detailArtifact.category !== 'image') return
    void loadPreviewRequest(detailArtifact)
  }, [detailArtifact, loadPreviewRequest])

  const adoptSelected = async () => {
    if (!scanResult || selectedIndices.length === 0) return
    setBusy(true)
    try {
      const adopted = await api.adoptArtifactCandidates(scanResult.candidates, selectedIndices)
      setScanResult(null)
      setSelectedIndices([])
      await loadArtifacts()
      toast.success(`${copy.adopt}: ${adopted.length}`)
    } catch (adoptError) {
      toast.error(String(adoptError))
    } finally {
      setBusy(false)
    }
  }

  const refreshHealth = async (ids: string[] = []) => {
    if (!desktopAvailable) {
      toast.error(copy.desktopUnavailable)
      return
    }
    setRefreshing(true)
    try {
      const refreshed = await api.refreshArtifactHealth(ids)
      if (detailArtifact && (ids.length === 0 || ids.includes(detailArtifact.id))) {
        invalidatePreview()
        setDetailArtifact(refreshed.find((artifact) => artifact.id === detailArtifact.id) ?? null)
      }
      await loadArtifacts()
      toast.success(copy.refresh)
    } catch (refreshError) {
      toast.error(String(refreshError))
    } finally {
      setRefreshing(false)
    }
  }

  const removeRecord = async () => {
    if (!removeTarget) return
    setBusy(true)
    try {
      await api.removeArtifact(removeTarget.id)
      setRemoveTarget(null)
      await loadArtifacts()
      toast.success(copy.removeRecord)
    } catch (removeError) {
      toast.error(String(removeError))
    } finally {
      setBusy(false)
    }
  }

  const copyPath = async (artifact: Artifact) => {
    try {
      await navigator.clipboard.writeText(artifact.path)
      toast.success(copy.copyPath)
    } catch {
      toast.error(copy.browserOnly)
    }
  }

  const runDesktopAction = async (action: 'reveal' | 'open', artifact: Artifact) => {
    if (!desktopAvailable) {
      toast.error(copy.desktopUnavailable)
      return
    }
    try {
      if (action === 'reveal') await api.revealArtifact(artifact.id)
      else await api.openArtifact(artifact.id)
    } catch (actionError) {
      toast.error(String(actionError))
    }
  }

  return (
    <div className="flex h-full min-w-0 flex-col bg-bg-base">
      <header className="artifact-page-header border-b border-border bg-bg-card px-4 py-4 sm:px-6">
        <div className="artifact-page-header-content flex flex-col gap-4">
          <div>
            <h1 className="text-2xl font-semibold tracking-tight text-text-primary">{copy.title}</h1>
            <p className="mt-1 max-w-3xl text-sm leading-6 text-text-secondary">{copy.subtitle}</p>
          </div>
          <div className="flex flex-wrap gap-2">
            <Button variant="outline" className="min-h-11 cursor-pointer" onClick={() => setRootsOpen(true)}>
              <FolderCog className="mr-1 h-4 w-4" />{copy.manageRoots}
            </Button>
            <Button variant="outline" className="min-h-11 cursor-pointer" onClick={() => void refreshHealth()} disabled={refreshing || total === 0 || !desktopAvailable}>
              <HeartPulse className={cn('mr-1 h-4 w-4', refreshing && 'animate-pulse motion-reduce:animate-none')} />{copy.refresh}
            </Button>
            <Button className="min-h-11 cursor-pointer" onClick={() => void startScan()} disabled={busy || enabledRoots.length === 0 || !desktopAvailable}>
              <FolderSearch className="mr-1 h-4 w-4" />{copy.scan}
            </Button>
            <Button className="min-h-11 cursor-pointer" variant="outline" onClick={() => void startQuickScan()} disabled={busy || enabledRoots.length === 0 || !desktopAvailable}>
              <RefreshCw className="mr-1 h-4 w-4" />{copy.quickScan}
            </Button>
          </div>
        </div>
      </header>

      {!desktopAvailable && (
        <div className="border-b border-status-warning/30 bg-status-warning/10 px-4 py-3 text-sm leading-6 text-text-secondary sm:px-6" role="status">
          <span className="font-medium text-status-warning">{copy.browserOnly}.</span> {copy.desktopUnavailable}
        </div>
      )}

      <main className="min-h-0 flex-1 overflow-y-auto p-4 sm:p-6">
        <div className="artifact-workspace-container mx-auto max-w-[1500px]">
          <div className="artifact-workspace grid gap-5">
          <ArtifactProjectSidebar
            projects={projects}
            selected={selectedProject}
            copy={copy}
            onSelect={selectProject}
            onCreate={() => { setEditingProject(null); setProjectDialogOpen(true) }}
            onEdit={(project) => { setEditingProject(project); setProjectDialogOpen(true) }}
            onDelete={openDeleteProjectDialog}
          />
          <div className="min-w-0 space-y-5">
          <section className="grid gap-px overflow-hidden rounded-lg border border-border bg-border sm:grid-cols-3" aria-label="Artifact summary">
            {summary.map(({ label, value, icon: Icon }) => (
              <div key={label} className="flex items-center gap-3 bg-bg-card px-4 py-3">
                <div className="flex h-10 w-10 items-center justify-center rounded-md bg-bg-hover text-brand-primary">
                  <Icon className="h-5 w-5" aria-hidden="true" />
                </div>
                <div>
                  <p className="text-2xl font-semibold tabular-nums text-text-primary">{value}</p>
                  <p className="text-xs text-text-muted">{label}</p>
                </div>
              </div>
            ))}
          </section>

          {!preferencesLoading && preferences.roots.length === 0 && artifacts.length > 0 && (
            <section className="flex flex-col gap-3 rounded-lg border border-status-warning/30 bg-status-warning/10 p-4 sm:flex-row sm:items-center sm:justify-between" role="status">
              <div>
                <h2 className="font-medium text-text-primary">{copy.noRootsTitle}</h2>
                <p className="mt-1 text-sm leading-6 text-text-secondary">{copy.noRootsBody}</p>
              </div>
              <Button type="button" variant="outline" className="shrink-0" onClick={() => setRootsOpen(true)}>{copy.addRoot}</Button>
            </section>
          )}

          {(preferences.roots.length > 0 || artifacts.length > 0) && (
            <section className="grid gap-3 rounded-lg border border-border bg-bg-card p-3 xl:grid-cols-[minmax(220px,1fr)_repeat(4,minmax(130px,auto))]">
              <label className="relative block">
                <span className="sr-only">{copy.search}</span>
                <Search className="absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-text-muted" aria-hidden="true" />
                <Input value={query.search ?? ''} onChange={(event) => setQuery({ search: event.target.value })} className="h-11 pl-9" placeholder={copy.search} />
              </label>
              <FilterSelect
                label={copy.allCategories}
                value={query.categories[0] ?? 'all'}
                onChange={(value) => setQuery({ categories: value === 'all' ? [] : [value as ArtifactCategory] })}
                options={[['all', copy.allCategories], ['image', copy.imageCategory], ['document', copy.documentCategory], ['code', copy.codeCategory], ['data', copy.dataCategory], ['archive', copy.archiveCategory]]}
              />
              <Input
                aria-label={copy.tagFilter}
                value={query.tags?.[0] ?? ''}
                onChange={(event) => {
                  const tag = event.target.value.trim()
                  setQuery({ tags: tag ? [tag] : [] })
                }}
                className="h-11"
                placeholder={copy.tagFilter}
              />
              <FilterSelect
                label={copy.favoriteFilter}
                value={query.favoriteOnly ? 'favorite' : 'all'}
                onChange={(value) => setQuery({ favoriteOnly: value === 'favorite' })}
                options={[['all', copy.allFavoriteStatuses], ['favorite', copy.favoritesOnly]]}
              />
              <FilterSelect
                label={copy.workspaceView}
                value={query.view ?? 'all'}
                onChange={(value) => setQuery({ view: value as typeof query.view })}
                options={[['all', copy.all], ['recent_added', copy.recentAdded], ['recent_modified', copy.recentModified], ['invalid', copy.invalidArtifacts]]}
              />
              <FilterSelect
                label={copy.allSources}
                value={query.sources[0] ?? 'all'}
                onChange={(value) => setQuery({ sources: value === 'all' ? [] : [value] })}
                options={[['all', copy.allSources], ...sources.map((source) => [source, source] as [string, string])]}
              />
              <FilterSelect
                label={copy.allStatuses}
                value={query.statuses[0] ?? 'all'}
                onChange={(value) => setQuery({ statuses: value === 'all' ? [] : [value as ArtifactStatus] })}
                options={[['all', copy.allStatuses], ['healthy', copy.healthy], ['missing', copy.missing], ['inaccessible', copy.inaccessible], ['type_changed', copy.typeChanged]]}
              />
              <FilterSelect
                label={copy.sortNewest}
                value={query.sortBy}
                onChange={(value) => setQuery({ sortBy: value as typeof query.sortBy })}
                options={[['created_at', copy.sortNewest], ['modified_at', copy.sortModified], ['name', copy.sortName], ['size_bytes', copy.sortSize]]}
              />
            </section>
          )}

          {error && (
            <div className="flex items-center justify-between gap-4 rounded-lg border border-status-error/30 bg-status-error/10 p-4 text-sm text-status-error">
              <span>{error}</span><Button variant="outline" onClick={() => void loadArtifacts()}>{copy.retry}</Button>
            </div>
          )}

          {loading || preferencesLoading ? (
            <div className="space-y-2">{Array.from({ length: 5 }).map((_, index) => <Skeleton key={index} className="h-20 w-full rounded-lg" />)}</div>
          ) : preferences.roots.length === 0 && artifacts.length === 0 ? (
            <EmptyState icon={FolderSearch} title={copy.noRootsTitle} body={copy.noRootsBody} action={copy.addRoot} onAction={() => setRootsOpen(true)} />
          ) : artifacts.length === 0 ? (
            <EmptyState icon={Library} title={copy.emptyTitle} body={copy.emptyBody} action={copy.scan} onAction={() => void startScan()} disabled={!desktopAvailable || enabledRoots.length === 0} />
          ) : (
            <section className="artifact-list overflow-hidden rounded-lg border border-border bg-bg-card" aria-label={copy.title}>
              <div className="artifact-list-header grid-cols-[minmax(260px,1fr)_110px_130px_130px_190px] gap-4 border-b border-border bg-bg-hover/40 px-4 py-2 text-xs font-medium uppercase tracking-wider text-text-muted">
                <span>{copy.artifactColumn}</span><span>{copy.typeColumn}</span><span>{copy.sourceColumn}</span><span>{copy.statusColumn}</span><span className="text-right">{copy.actionsColumn}</span>
              </div>
              <div className="divide-y divide-border">
                {artifacts.map((artifact) => (
                  <ArtifactRow
                    key={artifact.id}
                    artifact={artifact}
                    copy={copy}
                    desktopAvailable={desktopAvailable}
                    refreshing={refreshing}
                    onCopy={() => void copyPath(artifact)}
                    onReveal={() => void runDesktopAction('reveal', artifact)}
                    onOpen={() => void runDesktopAction('open', artifact)}
                    onRefresh={() => void refreshHealth([artifact.id])}
                    onRemove={() => setRemoveTarget(artifact)}
                    onDetails={() => { invalidatePreview(); setDetailArtifact(artifact) }}
                  />
                ))}
              </div>
            </section>
          )}

          {totalPages > 1 && (
            <nav className="flex items-center justify-end gap-3" aria-label={copy.pagination}>
              <Button variant="outline" disabled={query.page <= 1} onClick={() => setQuery({ page: query.page - 1 })}>{copy.previous}</Button>
              <span className="text-sm tabular-nums text-text-muted">{query.page} / {totalPages}</span>
              <Button variant="outline" disabled={query.page >= totalPages} onClick={() => setQuery({ page: query.page + 1 })}>{copy.next}</Button>
            </nav>
          )}
          </div>
          </div>
        </div>
      </main>

      <ArtifactRootsDialog open={rootsOpen} preferences={preferences} projects={projects} copy={copy} busy={busy} desktopAvailable={desktopAvailable} onOpenChange={setRootsOpen} onSave={saveRoots} />
      <ArtifactPreviewDialog result={scanResult} selectedIndices={selectedIndices} copy={copy} busy={busy} onSelectedIndicesChange={setSelectedIndices} onClose={() => { setScanResult(null); setSelectedIndices([]) }} onAdopt={() => void adoptSelected()} />
      <ArtifactQuickScanPreview result={incrementalResult} selectedIndices={incrementalSelected} busy={busy} copy={copy} onSelectedIndicesChange={setIncrementalSelected} onClose={() => { setIncrementalResult(null); setIncrementalSelected([]) }} onAdopt={() => void adoptChanges()} />
      <ArtifactProjectDialog open={projectDialogOpen} project={editingProject} copy={copy} busy={busy} onOpenChange={(open) => { setProjectDialogOpen(open); if (!open) setEditingProject(null) }} onSave={saveProject} />
      <ArtifactDetail
        artifact={detailArtifact}
        projects={projects}
        copy={copy}
        busy={busy}
        preview={previewState}
        desktopAvailable={desktopAvailable}
        onOpenChange={(open) => { if (!open) { invalidatePreview(); setDetailArtifact(null) } }}
        onLoadPreview={loadPreview}
        onOpen={() => { if (detailArtifact) void runDesktopAction('open', detailArtifact) }}
        onReveal={() => { if (detailArtifact) void runDesktopAction('reveal', detailArtifact) }}
        onSave={saveMetadata}
      />
      <ScanProgressDialog progress={scanProgress.progress} cancelling={scanProgress.cancelling} title={copy.scan} scanningLabel={copy.scan} cancellingLabel={`${copy.cancel}…`} cancelLabel={copy.cancel} checkedLabel={copy.checkedCount} candidateLabel={copy.candidateCount} phaseLabel={copy.scanPhase} onCancel={() => void scanProgress.cancel()} />
      <Dialog open={removeTarget !== null} onOpenChange={(open) => { if (!open) setRemoveTarget(null) }}>
        <DialogContent>
          <DialogHeader><DialogTitle>{copy.removeTitle}</DialogTitle><DialogDescription>{copy.removeBody}</DialogDescription></DialogHeader>
          <div className="rounded-md bg-bg-hover px-3 py-2 font-mono text-xs text-text-secondary">{removeTarget?.path}</div>
          <DialogFooter>
            <Button variant="outline" onClick={() => setRemoveTarget(null)} disabled={busy}>{copy.cancel}</Button>
            <Button variant="destructive" onClick={() => void removeRecord()} disabled={busy}>{copy.removeRecord}</Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
      <Dialog open={deleteProjectTarget !== null} onOpenChange={(open) => { if (!open) closeDeleteProjectDialog() }}>
        <DialogContent>
          <DialogHeader><DialogTitle>{copy.deleteProjectTitle}</DialogTitle><DialogDescription>{copy.deleteProjectBody}</DialogDescription></DialogHeader>
          <div className="rounded-md bg-bg-hover px-3 py-2 text-sm text-text-secondary">
            <p className="font-medium text-text-primary">{deleteProjectTarget?.name}</p>
            <p className="mt-1">{copy.deleteProjectImpact(deleteProjectImpact?.rootCount ?? deleteProjectTarget?.rootCount ?? 0, deleteProjectImpact?.artifactCount ?? deleteProjectTarget?.artifactCount ?? 0)}</p>
          </div>
          <DialogFooter><Button variant="outline" onClick={closeDeleteProjectDialog} disabled={busy}>{copy.cancel}</Button><Button variant="destructive" onClick={() => void deleteProject()} disabled={busy}>{copy.deleteProjectAction}</Button></DialogFooter>
        </DialogContent>
      </Dialog>
    </div>
  )
}

function FilterSelect({ label, value, options, onChange }: { label: string; value: string; options: [string, string][]; onChange: (value: string) => void }) {
  return (
    <label>
      <span className="sr-only">{label}</span>
      <select aria-label={label} value={value} onChange={(event) => onChange(event.target.value)} className="h-11 w-full cursor-pointer rounded-md border border-border bg-bg-base px-3 text-sm text-text-secondary outline-none transition-colors focus-visible:ring-2 focus-visible:ring-brand-primary">
        {options.map(([optionValue, optionLabel]) => <option key={optionValue} value={optionValue}>{optionLabel}</option>)}
      </select>
    </label>
  )
}

function EmptyState({ icon: Icon, title, body, action, disabled, onAction }: { icon: typeof Library; title: string; body: string; action: string; disabled?: boolean; onAction: () => void }) {
  return (
    <section className="flex min-h-80 flex-col items-center justify-center rounded-lg border border-dashed border-border bg-bg-card px-6 text-center">
      <div className="mb-4 flex h-14 w-14 items-center justify-center rounded-lg bg-bg-hover text-brand-primary"><Icon className="h-7 w-7" aria-hidden="true" /></div>
      <h2 className="text-lg font-semibold text-text-primary">{title}</h2>
      <p className="mt-2 max-w-xl text-sm leading-6 text-text-secondary">{body}</p>
      <Button className="mt-5 min-h-11" onClick={onAction} disabled={disabled}>{action}</Button>
    </section>
  )
}

function ArtifactRow({ artifact, copy, desktopAvailable, refreshing, onCopy, onReveal, onOpen, onRefresh, onRemove, onDetails }: {
  artifact: Artifact
  copy: ReturnType<typeof getArtifactCopy>
  desktopAvailable: boolean
  refreshing: boolean
  onCopy: () => void
  onReveal: () => void
  onOpen: () => void
  onRefresh: () => void
  onRemove: () => void
  onDetails: () => void
}) {
  const Icon = categoryIcon(artifact.category)
  const canOpen = artifact.category !== 'code' && artifact.status === 'healthy' && desktopAvailable
  return (
    <article className="artifact-row grid gap-3 px-4 py-3 transition-colors hover:bg-bg-hover/40">
      <div className="flex min-w-0 items-center gap-3">
        <div className="flex h-11 w-11 shrink-0 items-center justify-center rounded-md bg-bg-hover text-brand-primary"><Icon className="h-5 w-5" aria-hidden="true" /></div>
        <div className="min-w-0">
          <p className="truncate font-medium text-text-primary" title={artifact.name}>{artifact.name}</p>
          <p className="mt-1 truncate font-mono text-xs text-text-muted" title={artifact.path}>{artifact.path}</p>
          <p className="mt-1 text-xs tabular-nums text-text-muted">{formatBytes(artifact.sizeBytes)} · {formatDate(artifact.modifiedAt)}</p>
        </div>
      </div>
      <Badge variant="outline" className="w-fit">{categoryLabel(artifact.category, copy)}</Badge>
      <span className="truncate text-sm text-text-secondary">{artifact.source}</span>
      <StatusBadge status={artifact.status} copy={copy} />
      <div className="artifact-row-actions flex flex-wrap justify-start gap-1">
        <ActionButton label={artifact.category === 'image' ? copy.previewImage : copy.viewDetails} onClick={onDetails}><Eye className="h-4 w-4" /></ActionButton>
        <ActionButton label={copy.copyPath} onClick={onCopy}><Clipboard className="h-4 w-4" /></ActionButton>
        <ActionButton label={copy.reveal} onClick={onReveal} disabled={!desktopAvailable || artifact.status !== 'healthy'}><FolderOpen className="h-4 w-4" /></ActionButton>
        <ActionButton label={copy.open} onClick={onOpen} disabled={!canOpen}><ExternalLink className="h-4 w-4" /></ActionButton>
        <ActionButton label={copy.recheck} onClick={onRefresh} disabled={!desktopAvailable || refreshing}><RefreshCw className={cn('h-4 w-4', refreshing && 'animate-spin motion-reduce:animate-none')} /></ActionButton>
        <ActionButton label={copy.removeRecord} onClick={onRemove}><Trash2 className="h-4 w-4 text-status-error" /></ActionButton>
      </div>
    </article>
  )
}

function ActionButton({ label, disabled, onClick, children }: { label: string; disabled?: boolean; onClick: () => void; children: ReactNode }) {
  return <Button type="button" variant="ghost" size="icon" className="h-11 w-11 cursor-pointer disabled:cursor-not-allowed" aria-label={label} title={label} disabled={disabled} onClick={onClick}>{children}</Button>
}

function StatusBadge({ status, copy }: { status: ArtifactStatus; copy: ReturnType<typeof getArtifactCopy> }) {
  const labels = { healthy: copy.healthy, missing: copy.missing, inaccessible: copy.inaccessible, type_changed: copy.typeChanged }
  return (
    <Badge variant="outline" className={cn('w-fit', status === 'healthy' && 'border-status-success/40 text-status-success', status === 'missing' && 'border-status-error/40 text-status-error', (status === 'inaccessible' || status === 'type_changed') && 'border-status-warning/40 text-status-warning')}>
      {labels[status]}
    </Badge>
  )
}

function categoryIcon(category: ArtifactCategory) {
  if (category === 'image') return FileImage
  if (category === 'document') return FileText
  if (category === 'code') return Code2
  if (category === 'data') return Database
  return Archive
}

function categoryLabel(category: ArtifactCategory, copy: ReturnType<typeof getArtifactCopy>) {
  if (category === 'image') return copy.imageCategory
  if (category === 'document') return copy.documentCategory
  if (category === 'code') return copy.codeCategory
  if (category === 'data') return copy.dataCategory
  return copy.archiveCategory
}

function formatBytes(bytes: number) {
  if (bytes < 1024) return `${bytes} B`
  if (bytes < 1024 ** 2) return `${(bytes / 1024).toFixed(1)} KB`
  if (bytes < 1024 ** 3) return `${(bytes / 1024 ** 2).toFixed(1)} MB`
  return `${(bytes / 1024 ** 3).toFixed(1)} GB`
}

function formatDate(value: string) {
  const date = new Date(value)
  return Number.isNaN(date.getTime()) ? value : date.toLocaleString()
}
