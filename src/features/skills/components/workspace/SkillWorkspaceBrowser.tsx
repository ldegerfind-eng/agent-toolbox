import { useEffect, useMemo, useRef, useState } from 'react'
import { AlertTriangle, FolderCog, FolderSync, LoaderCircle, RefreshCw } from 'lucide-react'
import { open as openDialog } from '@tauri-apps/plugin-dialog'
import { toast } from 'sonner'
import { Button } from '@/components/ui/button'
import { useScanProgress } from '@/features/discovery/hooks/useScanProgress'
import * as workspaceApi from '../../services/skillWorkspaceApi'
import type { ProjectSkill, ProjectWorkspace, SkillWorkspacePreferences, SkillWorkspaceSnapshot, SkillWorkspaceUiState, ToolSkillRoot, WorkspaceSkillPackageListing } from '../../types/workspace'
import { collectExplorerDirectoryIds, skillExpansionId, type ExplorerDirectoryNode } from '../../utils/workspaceExplorerTree'
import { ProjectTree, ScanErrorPanel } from './ProjectTree'
import { SkillDetailsPanel } from './SkillDetailsPanel'
import { SkillWorkspaceSettingsDialog } from './SkillWorkspaceSettingsDialog'
import { WorkspaceScanProgress } from './WorkspaceScanProgress'

export function SkillWorkspaceBrowser() {
  const scanProgress = useScanProgress('skills')
  const [preferences, setPreferences] = useState<SkillWorkspacePreferences>()
  const [snapshot, setSnapshot] = useState<SkillWorkspaceSnapshot>()
  const [loadingPreferences, setLoadingPreferences] = useState(true)
  const [scanning, setScanning] = useState(false)
  const [settingsOpen, setSettingsOpen] = useState(false)
  const [settingsSaving, setSettingsSaving] = useState(false)
  const [expandedProjectIds, setExpandedProjectIds] = useState<Set<string>>(new Set())
  const [expandedRootIds, setExpandedRootIds] = useState<Set<string>>(new Set())
  const [selectedSkill, setSelectedSkill] = useState<ProjectSkill>()
  const [selectedFilePath, setSelectedFilePath] = useState<string>()
  const [selectedDirectory, setSelectedDirectory] = useState<ExplorerDirectoryNode>()
  const [packageListings, setPackageListings] = useState<Record<string, WorkspaceSkillPackageListing | undefined>>({})
  const [loadingPackageIds, setLoadingPackageIds] = useState<Set<string>>(new Set())
  const [skillContent, setSkillContent] = useState('')
  const [contentLoading, setContentLoading] = useState(false)
  const [contentError, setContentError] = useState<string>()
  const [configurationChanged, setConfigurationChanged] = useState(false)
  const contentRequestRef = useRef(0)
  const packageGenerationRef = useRef(0)
  const packageListingsRef = useRef<Record<string, WorkspaceSkillPackageListing | undefined>>({})
  const loadingPackageIdsRef = useRef<Set<string>>(new Set())
  const uiStateRef = useRef<SkillWorkspaceUiState>()
  const uiSaveChainRef = useRef(Promise.resolve())

  useEffect(() => {
    let active = true
    workspaceApi.getSkillWorkspacePreferences()
      .then((loaded) => {
        if (!active) return
        setPreferences(loaded)
        uiStateRef.current = loaded.uiState
        setExpandedProjectIds(new Set(loaded.uiState.expandedProjectIds))
        setExpandedRootIds(new Set(loaded.uiState.expandedRootIds))
      })
      .catch((error) => toast.error(String(error)))
      .finally(() => active && setLoadingPreferences(false))
    return () => { active = false }
  }, [])

  const selectedSkillId = selectedSkill?.skillId
  const currentUiState = (): SkillWorkspaceUiState => ({
    projectOrder: preferences?.uiState.projectOrder ?? [],
    expandedProjectIds: [...expandedProjectIds],
    expandedToolGroupIds: [],
    expandedRootIds: [...expandedRootIds],
    selectedSkillId,
    groupSkillsByRoot: true,
  })

  const persistUiState = (next: Partial<SkillWorkspaceUiState> = {}) => {
    const uiState = { ...(uiStateRef.current ?? currentUiState()), ...next }
    uiStateRef.current = uiState
    uiSaveChainRef.current = uiSaveChainRef.current
      .catch(() => undefined)
      .then(async () => {
        const saved = await workspaceApi.saveSkillWorkspaceUiState(uiState)
        setPreferences(saved)
      })
      .catch((error) => toast.error(String(error)))
  }

  const toggleSetValue = (current: Set<string>, value: string, setter: (next: Set<string>) => void, persist: (ids: string[]) => void) => {
    const next = new Set(current)
    if (next.has(value)) next.delete(value)
    else next.add(value)
    setter(next)
    persist([...next])
  }

  const resetPackageListings = () => {
    packageGenerationRef.current += 1
    packageListingsRef.current = {}
    loadingPackageIdsRef.current = new Set()
    setPackageListings({})
    setLoadingPackageIds(new Set())
  }

  const ensureSkillPackage = async (snapshotId: string, skill: ProjectSkill) => {
    if (packageListingsRef.current[skill.skillId] || loadingPackageIdsRef.current.has(skill.skillId)) return
    const generation = packageGenerationRef.current
    const nextLoading = new Set(loadingPackageIdsRef.current)
    nextLoading.add(skill.skillId)
    loadingPackageIdsRef.current = nextLoading
    setLoadingPackageIds(nextLoading)
    try {
      const listing = await workspaceApi.listScannedSkillPackageFiles(snapshotId, skill.skillId)
      if (packageGenerationRef.current !== generation) return
      const nextListings = { ...packageListingsRef.current, [skill.skillId]: listing }
      packageListingsRef.current = nextListings
      setPackageListings(nextListings)
    } catch (error) {
      if (packageGenerationRef.current === generation) toast.error(String(error))
    } finally {
      if (packageGenerationRef.current === generation) {
        const remaining = new Set(loadingPackageIdsRef.current)
        remaining.delete(skill.skillId)
        loadingPackageIdsRef.current = remaining
        setLoadingPackageIds(remaining)
      }
    }
  }

  const clearSelectedSkill = () => {
    contentRequestRef.current += 1
    setSelectedSkill(undefined)
    setSelectedFilePath(undefined)
    setSelectedDirectory(undefined)
    setSkillContent('')
    setContentError(undefined)
    persistUiState({ selectedSkillId: undefined })
  }

  const toggleProject = (projectId: string) => {
    const collapsing = expandedProjectIds.has(projectId)
    toggleSetValue(expandedProjectIds, projectId, setExpandedProjectIds, (ids) => persistUiState({ expandedProjectIds: ids }))
    if (collapsing && selectedSkill?.projectId === projectId) clearSelectedSkill()
  }

  const toggleRoot = (rootId: string) => {
    toggleSetValue(expandedRootIds, rootId, setExpandedRootIds, (ids) => persistUiState({ expandedRootIds: ids }))
  }

  const toggleSkill = (skill: ProjectSkill) => {
    const expansionId = skillExpansionId(skill)
    const expanding = !expandedRootIds.has(expansionId)
    toggleRoot(expansionId)
    if (expanding && snapshot?.snapshotId) void ensureSkillPackage(snapshot.snapshotId, skill)
  }

  const scan = async () => {
    setScanning(true)
    const scanId = scanProgress.begin()
    try {
      const nextSnapshot = await workspaceApi.scanSkillWorkspaces(scanId)
      contentRequestRef.current += 1
      setSnapshot(nextSnapshot)
      setSelectedSkill(undefined)
      setSelectedFilePath(undefined)
      setSelectedDirectory(undefined)
      setSkillContent('')
      setContentError(undefined)
      setContentLoading(false)
      setConfigurationChanged(false)
      resetPackageListings()
      const defaultProjectIds = [...nextSnapshot.projects.map((project) => project.projectId), ...(nextSnapshot.globalSkills.skillCount ? ['global'] : [])]
      const knownProjectIds = new Set(defaultProjectIds)
      const hasSavedExpansionState = uiStateRef.current?.groupSkillsByRoot === true
      const projectIds = new Set(hasSavedExpansionState ? [...expandedProjectIds].filter((id) => knownProjectIds.has(id)) : defaultProjectIds)
      const defaultDirectoryIds = collectExplorerDirectoryIds(nextSnapshot.projects, nextSnapshot.globalSkills.toolGroups)
      const knownDirectoryIds = new Set(defaultDirectoryIds)
      const directoryIds = new Set(hasSavedExpansionState ? [...expandedRootIds].filter((id) => knownDirectoryIds.has(id)) : defaultDirectoryIds)
      setExpandedProjectIds(projectIds)
      setExpandedRootIds(directoryIds)
      persistUiState({ expandedProjectIds: [...projectIds], expandedToolGroupIds: [], expandedRootIds: [...directoryIds], selectedSkillId: undefined, groupSkillsByRoot: true })
      nextSnapshot.projects
        .flatMap((project) => project.toolGroups.flatMap((group) => group.skills))
        .filter((skill) => skill.relativeToProject.trim() === '')
        .forEach((skill) => { void ensureSkillPackage(nextSnapshot.snapshotId, skill) })
      if (!nextSnapshot.complete) toast.warning('扫描达到安全限制，当前结果不完整。')
    } catch (error) {
      if (!String(error).toLowerCase().includes('cancel')) toast.error(String(error))
    } finally {
      scanProgress.finish()
      setScanning(false)
    }
  }

  const selectSkillFile = async (skill: ProjectSkill, path: string) => {
    const requestId = ++contentRequestRef.current
    setSelectedSkill(skill)
    setSelectedFilePath(path)
    setSelectedDirectory(undefined)
    setSkillContent('')
    setContentError(undefined)
    setContentLoading(true)
    persistUiState({ selectedSkillId: skill.skillId })
    const snapshotId = snapshot?.snapshotId
    if (!snapshotId) {
      setContentLoading(false)
      return
    }
    try {
      const content = path === 'SKILL.md'
        ? await workspaceApi.readScannedSkillContent(snapshotId, skill.skillId)
        : await workspaceApi.readScannedSkillPackageFile(snapshotId, skill.skillId, path)
      if (contentRequestRef.current === requestId) setSkillContent(content)
    } catch (error) {
      if (contentRequestRef.current === requestId) setContentError(String(error))
    } finally {
      if (contentRequestRef.current === requestId) setContentLoading(false)
    }
  }

  const selectSkill = (skill: ProjectSkill) => selectSkillFile(skill, 'SKILL.md')

  const selectDirectory = (directory: ExplorerDirectoryNode) => {
    const clearingSelectedSkill = Boolean(selectedSkill)
    contentRequestRef.current += 1
    setSelectedDirectory(directory)
    setSelectedSkill(undefined)
    setSelectedFilePath(undefined)
    setSkillContent('')
    setContentError(undefined)
    setContentLoading(false)
    if (clearingSelectedSkill) persistUiState({ selectedSkillId: undefined })
  }

  const revealSkill = async (skill: ProjectSkill) => {
    const snapshotId = snapshot?.snapshotId
    if (!snapshotId) return
    console.log('Reveal Skill', {
      projectId: skill.projectId,
      projectName: skill.projectName,
      toolKey: skill.toolKey,
      toolName: skill.toolName,
      skillId: skill.skillId,
      skillFolderName: skill.skillFolderName,
      skillPath: skill.skillPath,
      skillFilePath: skill.skillFilePath,
    })
    try {
      await workspaceApi.revealScannedSkill(snapshotId, skill.skillId)
    } catch (error) {
      toast.error(String(error))
    }
  }

  const openProject = async (project: ProjectWorkspace) => {
    if (!snapshot?.snapshotId) return
    try {
      await workspaceApi.openScannedWorkspaceDirectory(snapshot.snapshotId, project.projectId)
    } catch (error) {
      toast.error(String(error))
    }
  }

  const openRoot = async (root: ToolSkillRoot) => {
    if (!snapshot?.snapshotId) return
    try {
      await workspaceApi.openScannedToolRoot(snapshot.snapshotId, root.rootId)
    } catch (error) {
      toast.error(String(error))
    }
  }

  const openSkillFile = async (skill: ProjectSkill) => {
    if (!snapshot?.snapshotId) return
    try {
      await workspaceApi.openScannedSkillFile(snapshot.snapshotId, skill.skillId)
    } catch (error) {
      toast.error(String(error))
    }
  }

  const copyPath = async (path: string) => {
    try {
      await navigator.clipboard.writeText(path)
      toast.success('路径已复制')
    } catch {
      toast.error('无法复制路径')
    }
  }

  const saveSettings = async (sources: SkillWorkspacePreferences['sources'], adapters: SkillWorkspacePreferences['adapters']) => {
    setSettingsSaving(true)
    try {
      const saved = await workspaceApi.saveSkillWorkspaceConfiguration(sources, adapters)
      contentRequestRef.current += 1
      setPreferences(saved)
      setSnapshot(undefined)
      setSelectedSkill(undefined)
      setSelectedFilePath(undefined)
      setSelectedDirectory(undefined)
      setSkillContent('')
      setContentError(undefined)
      setContentLoading(false)
      resetPackageListings()
      setConfigurationChanged(true)
      setSettingsOpen(false)
      toast.success('项目来源和工具适配器已保存，请重新扫描')
    } catch (error) {
      toast.error(String(error))
    } finally {
      setSettingsSaving(false)
    }
  }

  const browseDirectory = async () => {
    try {
      const selected = await openDialog({ directory: true, multiple: false })
      return typeof selected === 'string' ? selected : null
    } catch {
      toast.error('目录选择需要在桌面应用中操作')
      return null
    }
  }

  const scanErrors = snapshot?.globalSkills.scanErrors ?? []
  const hasEnabledSources = Boolean(preferences?.sources.some((source) => source.enabled))
  const hasEnabledGlobalRoots = Boolean(preferences?.adapters.some((adapter) => adapter.enabled && adapter.globalSkillPaths.some((path) => path.trim())))
  const canScan = hasEnabledSources || hasEnabledGlobalRoots
  const workspaceSummary = useMemo(() => {
    if (!snapshot) return '配置来源后开始实时扫描。'
    return `已扫描 ${snapshot.scannedDirectories} 个唯一目录，发现 ${snapshot.projects.length} 个项目和 ${snapshot.projects.reduce((total, project) => total + project.skillCount, 0)} 个项目 Skill。`
  }, [snapshot])

  return (
    <section className="flex min-h-0 flex-1 flex-col" aria-label="本地 AI Skill 项目浏览器">
      <div className="flex flex-wrap items-center justify-between gap-3 border-b border-border px-6 py-4">
        <div><h1 className="text-2xl font-semibold text-text-primary">本地 AI Skill 项目浏览器</h1><p className="mt-1 text-sm text-text-muted">{workspaceSummary}</p></div>
        <div className="flex flex-wrap gap-2">
          <Button variant="outline" size="sm" onClick={() => setSettingsOpen(true)} disabled={loadingPreferences || scanning}><FolderCog className="mr-1 h-4 w-4" />项目与工具设置</Button>
          <Button
            size="sm"
            onClick={() => void scan()}
            disabled={loadingPreferences || scanning || !canScan}
            title={!loadingPreferences && !scanning && !canScan ? '请先添加项目来源，或为已启用的 AI 工具配置全局 Skill 路径' : undefined}
          ><FolderSync className={`mr-1 h-4 w-4 ${scanning ? 'animate-spin' : ''}`} />{scanning ? '正在扫描…' : '扫描项目 Skill'}</Button>
        </div>
      </div>
      <WorkspaceScanProgress scanning={scanning} progress={scanProgress.progress} cancelling={scanProgress.cancelling} onCancel={() => void scanProgress.cancel()} />
      {snapshot && <div className="border-b border-border px-6 py-2 text-sm text-text-secondary">{snapshot.complete ? '实时扫描完成' : '结果不完整'}</div>}
      <div className="grid min-h-0 flex-1 gap-4 overflow-auto p-6 xl:grid-cols-[minmax(20rem,0.9fr)_minmax(28rem,1.1fr)]">
        <div className="space-y-3">
          <ScanErrorPanel projects={snapshot?.projects ?? []} globalErrors={scanErrors} />
          {snapshot && snapshot.warnings.length > 0 && <SnapshotWarnings warnings={snapshot.warnings} />}
          {snapshot ? <ProjectTree projects={snapshot.projects} globalGroups={snapshot.globalSkills.toolGroups} globalSkillCount={snapshot.globalSkills.skillCount} expandedProjectIds={expandedProjectIds} expandedRootIds={expandedRootIds} selectedSkillId={selectedSkillId} selectedFilePath={selectedFilePath} selectedDirectoryId={selectedDirectory?.id} packageListings={packageListings} loadingPackageIds={loadingPackageIds} onToggleProject={toggleProject} onToggleRoot={toggleRoot} onToggleSkill={toggleSkill} onSelectDirectory={selectDirectory} onSelectSkill={(skill) => void selectSkill(skill)} onSelectSkillFile={(skill, path) => void selectSkillFile(skill, path)} onRevealSkill={(skill) => void revealSkill(skill)} onOpenProject={(project) => void openProject(project)} onOpenRoot={(root) => void openRoot(root)} /> : <WorkspacePlaceholder loading={loadingPreferences} canScan={canScan} configurationChanged={configurationChanged} onOpenSettings={() => setSettingsOpen(true)} onScan={() => void scan()} />}
        </div>
        <SkillDetailsPanel skill={selectedSkill} selectedFilePath={selectedFilePath} directory={selectedDirectory} content={skillContent} loading={contentLoading} error={contentError} onCopyPath={(path) => void copyPath(path)} onReveal={(skill) => void revealSkill(skill)} onOpenFile={(skill) => void openSkillFile(skill)} />
      </div>
      <SkillWorkspaceSettingsDialog open={settingsOpen} preferences={preferences} busy={settingsSaving} onOpenChange={setSettingsOpen} onBrowseDirectory={browseDirectory} onSave={saveSettings} />
    </section>
  )
}

function SnapshotWarnings({ warnings }: { warnings: string[] }) {
  return (
    <div role="status" aria-label="扫描警告" className="rounded-md border border-status-warning/40 bg-status-warning/5 p-3 text-sm text-text-secondary">
      <div className="flex items-center gap-2 font-medium text-text-primary"><AlertTriangle className="h-4 w-4 text-status-warning" />扫描警告</div>
      <ul className="mt-2 space-y-1 pl-6">{warnings.map((warning, index) => <li key={`${index}:${warning}`} className="list-disc break-all">{warning}</li>)}</ul>
    </div>
  )
}

function WorkspacePlaceholder({ loading, canScan, configurationChanged, onOpenSettings, onScan }: { loading: boolean; canScan: boolean; configurationChanged: boolean; onOpenSettings: () => void; onScan: () => void }) {
  if (loading) return <div className="flex min-h-72 items-center justify-center rounded-lg border border-border"><LoaderCircle className="h-6 w-6 animate-spin text-brand-primary" /></div>
  return <div className="flex min-h-72 flex-col items-center justify-center rounded-lg border border-dashed border-border px-6 text-center"><RefreshCw className="mb-3 h-8 w-8 text-text-muted" /><p className="font-medium text-text-primary">{configurationChanged ? '配置已更新，请重新扫描' : canScan ? '开始实时扫描' : '先配置扫描范围'}</p><p className="mt-1 max-w-md text-sm leading-6 text-text-muted">{canScan ? '扫描项目来源以及各 AI 工具的全局 Skill 路径，并整体替换上一次结果。' : '添加项目来源，或为已启用的 AI 工具配置全局 Skill 路径。'}</p><div className="mt-4 flex gap-2"><Button variant="outline" onClick={onOpenSettings}>项目与工具设置</Button>{canScan && <Button onClick={onScan}>扫描项目 Skill</Button>}</div></div>
}
