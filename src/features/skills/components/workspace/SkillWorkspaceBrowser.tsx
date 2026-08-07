import { useEffect, useMemo, useState } from 'react'
import { FolderCog, FolderSync, LoaderCircle, RefreshCw, X } from 'lucide-react'
import { open as openDialog } from '@tauri-apps/plugin-dialog'
import { toast } from 'sonner'
import { Button } from '@/components/ui/button'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Switch } from '@/components/ui/switch'
import { useScanProgress } from '@/features/discovery/hooks/useScanProgress'
import * as workspaceApi from '../../services/skillWorkspaceApi'
import type { ProjectSkill, ProjectToolGroup, ProjectWorkspace, SkillWorkspacePreferences, SkillWorkspaceSnapshot, SkillWorkspaceUiState, ToolSkillRoot } from '../../types/workspace'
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
  const [expandedToolGroupIds, setExpandedToolGroupIds] = useState<Set<string>>(new Set())
  const [expandedRootIds, setExpandedRootIds] = useState<Set<string>>(new Set())
  const [groupByRoot, setGroupByRoot] = useState(false)
  const [selectedSkill, setSelectedSkill] = useState<ProjectSkill>()
  const [skillContent, setSkillContent] = useState('')
  const [contentLoading, setContentLoading] = useState(false)
  const [contentError, setContentError] = useState<string>()
  const [pendingToolGroup, setPendingToolGroup] = useState<ProjectToolGroup>()

  useEffect(() => {
    let active = true
    workspaceApi.getSkillWorkspacePreferences()
      .then((loaded) => {
        if (!active) return
        setPreferences(loaded)
        setExpandedProjectIds(new Set(loaded.uiState.expandedProjectIds))
        setExpandedToolGroupIds(new Set(loaded.uiState.expandedToolGroupIds))
        setExpandedRootIds(new Set(loaded.uiState.expandedRootIds))
        setGroupByRoot(loaded.uiState.groupSkillsByRoot)
      })
      .catch((error) => toast.error(String(error)))
      .finally(() => active && setLoadingPreferences(false))
    return () => { active = false }
  }, [])

  const selectedSkillId = selectedSkill?.skillId
  const currentUiState = (): SkillWorkspaceUiState => ({
    projectOrder: preferences?.uiState.projectOrder ?? [],
    expandedProjectIds: [...expandedProjectIds],
    expandedToolGroupIds: [...expandedToolGroupIds],
    expandedRootIds: [...expandedRootIds],
    selectedSkillId,
    groupSkillsByRoot: groupByRoot,
  })

  const persistUiState = (next: Partial<SkillWorkspaceUiState> = {}) => {
    const uiState = { ...currentUiState(), ...next }
    void workspaceApi.saveSkillWorkspaceUiState(uiState)
      .then((saved) => setPreferences(saved))
      .catch((error) => toast.error(String(error)))
  }

  const toggleSetValue = (current: Set<string>, value: string, setter: (next: Set<string>) => void, persist: (ids: string[]) => void) => {
    const next = new Set(current)
    if (next.has(value)) next.delete(value)
    else next.add(value)
    setter(next)
    persist([...next])
  }

  const clearSelectedSkill = () => {
    setSelectedSkill(undefined)
    setSkillContent('')
    setContentError(undefined)
    persistUiState({ selectedSkillId: undefined })
  }

  const toggleProject = (projectId: string) => {
    const collapsing = expandedProjectIds.has(projectId)
    toggleSetValue(expandedProjectIds, projectId, setExpandedProjectIds, (ids) => persistUiState({ expandedProjectIds: ids }))
    if (collapsing && selectedSkill?.projectId === projectId) clearSelectedSkill()
  }

  const toggleToolGroup = (groupId: string) => {
    const collapsing = expandedToolGroupIds.has(groupId)
    toggleSetValue(expandedToolGroupIds, groupId, setExpandedToolGroupIds, (ids) => persistUiState({ expandedToolGroupIds: ids }))
    if (collapsing && selectedSkill && `${selectedSkill.projectId}:${selectedSkill.toolKey}` === groupId) clearSelectedSkill()
  }

  const toggleRoot = (rootId: string) => {
    const collapsing = expandedRootIds.has(rootId)
    toggleSetValue(expandedRootIds, rootId, setExpandedRootIds, (ids) => persistUiState({ expandedRootIds: ids }))
    if (collapsing && selectedSkill?.rootId === rootId) clearSelectedSkill()
  }

  const scan = async () => {
    setScanning(true)
    setSnapshot(undefined)
    setSelectedSkill(undefined)
    setSkillContent('')
    setContentError(undefined)
    const scanId = scanProgress.begin()
    try {
      const nextSnapshot = await workspaceApi.scanSkillWorkspaces(scanId)
      setSnapshot(nextSnapshot)
      if (expandedProjectIds.size === 0 && expandedToolGroupIds.size === 0) {
        const projectIds = new Set([...nextSnapshot.projects.map((project) => project.projectId), ...(nextSnapshot.globalSkills.skillCount ? ['global'] : [])])
        const groupIds = new Set([...nextSnapshot.projects.flatMap((project) => project.toolGroups.map((group) => group.groupId)), ...nextSnapshot.globalSkills.toolGroups.map((group) => group.groupId)])
        setExpandedProjectIds(projectIds)
        setExpandedToolGroupIds(groupIds)
        persistUiState({ expandedProjectIds: [...projectIds], expandedToolGroupIds: [...groupIds], selectedSkillId: undefined })
      }
      if (!nextSnapshot.complete) toast.warning('扫描达到安全限制，当前结果不完整。')
    } catch (error) {
      if (!String(error).toLowerCase().includes('cancel')) toast.error(String(error))
    } finally {
      scanProgress.finish()
      setScanning(false)
    }
  }

  const selectSkill = async (skill: ProjectSkill) => {
    setSelectedSkill(skill)
    setSkillContent('')
    setContentError(undefined)
    setContentLoading(true)
    persistUiState({ selectedSkillId: skill.skillId })
    const snapshotId = snapshot?.snapshotId
    if (!snapshotId) return
    try {
      setSkillContent(await workspaceApi.readScannedSkillContent(snapshotId, skill.skillId))
    } catch (error) {
      setContentError(String(error))
    } finally {
      setContentLoading(false)
    }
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
      await workspaceApi.saveSkillWorkspaceSources(sources)
      const saved = await workspaceApi.saveSkillWorkspaceAdapters(adapters)
      setPreferences(saved)
      setSettingsOpen(false)
      toast.success('项目来源和工具适配器已保存')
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
    return `已扫描 ${snapshot.scannedDirectories} 个目录，发现 ${snapshot.projects.length} 个项目和 ${snapshot.projects.reduce((total, project) => total + project.skillCount, 0)} 个项目 Skill。`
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
      <div className="flex flex-wrap items-center gap-3 border-b border-border px-6 py-3 text-sm text-text-secondary"><label className="flex cursor-pointer items-center gap-2"><Switch checked={groupByRoot} aria-label="按来源目录分层" onCheckedChange={(checked) => { setGroupByRoot(checked); persistUiState({ groupSkillsByRoot: checked }) }} />按来源目录分层</label>{snapshot && <span>{snapshot.complete ? '实时扫描完成' : '结果不完整'}</span>}</div>
      <div className="grid min-h-0 flex-1 gap-4 overflow-auto p-6 xl:grid-cols-[minmax(20rem,0.9fr)_minmax(28rem,1.1fr)]">
        <div className="space-y-3">
          <ScanErrorPanel projects={snapshot?.projects ?? []} globalErrors={scanErrors} />
          {snapshot ? <ProjectTree projects={snapshot.projects} globalGroups={snapshot.globalSkills.toolGroups} globalSkillCount={snapshot.globalSkills.skillCount} expandedProjectIds={expandedProjectIds} expandedToolGroupIds={expandedToolGroupIds} expandedRootIds={expandedRootIds} selectedSkillId={selectedSkillId} groupByRoot={groupByRoot} onToggleProject={toggleProject} onToggleToolGroup={toggleToolGroup} onToggleRoot={toggleRoot} onSelectSkill={(skill) => void selectSkill(skill)} onRevealSkill={(skill) => void revealSkill(skill)} onOpenProject={(project) => void openProject(project)} onOpenRoot={(root) => void openRoot(root)} onChooseRoot={setPendingToolGroup} /> : <WorkspacePlaceholder loading={loadingPreferences} canScan={canScan} onOpenSettings={() => setSettingsOpen(true)} onScan={() => void scan()} />}
        </div>
        <SkillDetailsPanel skill={selectedSkill} content={skillContent} loading={contentLoading} error={contentError} onCopyPath={(path) => void copyPath(path)} onReveal={(skill) => void revealSkill(skill)} onOpenFile={(skill) => void openSkillFile(skill)} />
      </div>
      <SkillWorkspaceSettingsDialog open={settingsOpen} preferences={preferences} busy={settingsSaving} onOpenChange={setSettingsOpen} onBrowseDirectory={browseDirectory} onSave={saveSettings} />
      <RootPicker group={pendingToolGroup} onClose={() => setPendingToolGroup(undefined)} onOpen={(root) => { setPendingToolGroup(undefined); void openRoot(root) }} />
    </section>
  )
}

function WorkspacePlaceholder({ loading, canScan, onOpenSettings, onScan }: { loading: boolean; canScan: boolean; onOpenSettings: () => void; onScan: () => void }) {
  if (loading) return <div className="flex min-h-72 items-center justify-center rounded-lg border border-border"><LoaderCircle className="h-6 w-6 animate-spin text-brand-primary" /></div>
  return <div className="flex min-h-72 flex-col items-center justify-center rounded-lg border border-dashed border-border px-6 text-center"><RefreshCw className="mb-3 h-8 w-8 text-text-muted" /><p className="font-medium text-text-primary">{canScan ? '开始实时扫描' : '先配置扫描范围'}</p><p className="mt-1 max-w-md text-sm leading-6 text-text-muted">{canScan ? '扫描项目来源以及各 AI 工具的全局 Skill 路径，并整体替换上一次结果。' : '添加项目来源，或为已启用的 AI 工具配置全局 Skill 路径。'}</p><div className="mt-4 flex gap-2"><Button variant="outline" onClick={onOpenSettings}>项目与工具设置</Button>{canScan && <Button onClick={onScan}>扫描项目 Skill</Button>}</div></div>
}

function RootPicker({ group, onClose, onOpen }: { group?: ProjectToolGroup; onClose: () => void; onOpen: (root: ToolSkillRoot) => void }) {
  return <Dialog open={Boolean(group)} onOpenChange={(open) => !open && onClose()}><DialogContent><DialogHeader><DialogTitle>选择来源目录</DialogTitle><DialogDescription>{group?.toolName} 在当前项目中有多个真实 Skills 根目录。请选择要打开的目录。</DialogDescription></DialogHeader><div className="space-y-2">{group?.roots.map((root) => <Button key={root.rootId} variant="outline" className="h-auto w-full justify-start whitespace-normal break-all text-left" onClick={() => onOpen(root)}>{root.relativeSkillsRoot || root.skillsRoot}</Button>)}</div><DialogFooter><Button variant="outline" onClick={onClose}><X className="mr-1 h-4 w-4" />取消</Button></DialogFooter></DialogContent></Dialog>
}
