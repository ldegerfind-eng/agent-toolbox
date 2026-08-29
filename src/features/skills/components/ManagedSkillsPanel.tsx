import { useEffect, useMemo, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { Download, FileText, Folder, FolderOpen, FolderSync, GitBranch, HardDrive, HeartPulse, Pencil, Plus, RefreshCw, Save, Search, Settings2, Trash2, Upload, X } from 'lucide-react'
import { open as openDialog } from '@tauri-apps/plugin-dialog'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Badge } from '@/components/ui/badge'
import { Skeleton } from '@/components/ui/skeleton'
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { toast } from 'sonner'
import { cn } from '@/lib/utils'
import { useSkillsStore } from '../stores/skillsStore'
import type { CreateSkillPayload, Skill, SkillScanResult, SkillScanScope } from '../types'
import * as api from '../services/skillsApi'
import AddSkillDialog from './AddSkillDialog'
import SkillPackageDialog from './SkillPackageDialog'
import DiscoveryPreviewDialog, { type DiscoveryPreviewItem } from '@/features/discovery/components/DiscoveryPreviewDialog'
import { getDiscoveryCopy } from '@/features/discovery/copy'
import JsonImportPreviewDialog from '@/features/discovery/components/JsonImportPreviewDialog'
import ScanProgressDialog from '@/features/discovery/components/ScanProgressDialog'
import { useScanProgress } from '@/features/discovery/hooks/useScanProgress'

type SkillGroupingMode = 'category' | 'source' | 'directory' | 'tag'
type SkillCategory = 'review' | 'ui' | 'career' | 'git' | 'writing' | 'general'

export default function ManagedSkillsPanel() {
  const { t, i18n } = useTranslation()
  const discoveryCopy = getDiscoveryCopy(i18n.language)
  const scanProgress = useScanProgress('skills')
  const { skills, loading, error, loadSkills, addSkill, removeSkill, removeSkills, updateSkillInList } = useSkillsStore()
  const [search, setSearch] = useState('')
  const [dialogOpen, setDialogOpen] = useState(false)
  const [editingSkill, setEditingSkill] = useState<Skill | null>(null)
  const [importOpen, setImportOpen] = useState(false)
  const [deleteTarget, setDeleteTarget] = useState<Skill | null>(null)
  const [syncingId, setSyncingId] = useState<string | null>(null)
  const [checkingHealth, setCheckingHealth] = useState(false)
  const [checkingHealthId, setCheckingHealthId] = useState<string | null>(null)
  const [sourceFilter, setSourceFilter] = useState('all')
  const [groupingMode, setGroupingMode] = useState<SkillGroupingMode>('source')
  const [groupFilter, setGroupFilter] = useState('all')
  const [packageSkill, setPackageSkill] = useState<Skill | null>(null)
  const [scanRootsOpen, setScanRootsOpen] = useState(false)
  const [scanRoots, setScanRoots] = useState<string[]>([])
  const [scanRootsLoading, setScanRootsLoading] = useState(false)
  const [scanResult, setScanResult] = useState<SkillScanResult | null>(null)
  const [selectedScanPaths, setSelectedScanPaths] = useState<string[]>([])
  const [scanSubmitting, setScanSubmitting] = useState(false)
  const [scanScope, setScanScope] = useState<SkillScanScope>({ mode: 'configured', roots: [] })
  const [scanScopeOpen, setScanScopeOpen] = useState(false)
  const [selectedScanRoots, setSelectedScanRoots] = useState<string[]>([])

  useEffect(() => { loadSkills() }, [loadSkills])

  const groupOptions = useMemo(() => buildSkillGroupOptions(skills, groupingMode), [skills, groupingMode])
  const filtered = skills.filter((skill) =>
    (sourceFilter === 'all' || getSkillSource(skill) === sourceFilter) &&
    (groupFilter === 'all' || getSkillGroupKey(skill, groupingMode) === groupFilter) &&
    (skill.name.toLowerCase().includes(search.toLowerCase()) ||
      skill.description?.toLowerCase().includes(search.toLowerCase()) ||
      skill.tags?.some((tag) => tag.toLowerCase().includes(search.toLowerCase()))))
  const sourceOptions = Array.from(new Set(skills.map(getSkillSource)))

  const openScanRoots = async () => {
    setScanRootsLoading(true)
    try {
      setScanRoots(await api.getSkillScanRoots())
      setScanRootsOpen(true)
    } catch (error) {
      toast.error(String(error))
    } finally {
      setScanRootsLoading(false)
    }
  }

  const saveScanRoots = async () => {
    setScanRootsLoading(true)
    try {
      setScanRoots(await api.saveSkillScanRoots(scanRoots))
      setScanRootsOpen(false)
      toast.success('扫描目录已保存')
    } catch (error) {
      toast.error(String(error))
    } finally {
      setScanRootsLoading(false)
    }
  }

  const chooseDirectory = async (onSelected: (path: string) => void) => {
    try {
      const selected = await openDialog({ directory: true, multiple: false })
      if (typeof selected === 'string') onSelected(selected)
    } catch {
      toast.error('项目目录选择需要在桌面应用中操作')
    }
  }

  const handleAdd = async (payload: CreateSkillPayload) => addSkill(await api.addSkill(payload))
  const handleEdit = async (payload: CreateSkillPayload) => {
    if (editingSkill) updateSkillInList(await api.updateSkill(editingSkill.id, payload))
  }
  const handleDelete = async () => {
    if (!deleteTarget) return
    await api.deleteSkill(deleteTarget.id)
    removeSkill(deleteTarget.id)
    setDeleteTarget(null)
  }
  const handleSync = async (skill: Skill) => {
    setSyncingId(skill.id)
    try {
      updateSkillInList(await api.syncSkill(skill.id))
      toast.success(t('skills.toast_synced', { name: skill.name }))
    } catch (error) {
      const message = String(error)
      if (message.includes('Refusing to replace unmanaged directory') && window.confirm(t('skills.replace_unmanaged_confirm', { defaultValue: 'The target directory already contains files not managed by Agent Toolbox. Back up and replace it?' }))) {
        try {
          updateSkillInList(await api.syncSkill(skill.id, true))
          toast.success(t('skills.toast_synced', { name: skill.name }))
        } catch (retryError) {
          toast.error(t('skills.toast_sync_failed', { error: String(retryError) }))
        }
      } else {
        toast.error(t('skills.toast_sync_failed', { error: message }))
      }
    } finally {
      setSyncingId(null)
    }
  }
  const handleCheckHealth = async (ids: string[] = []) => {
    if (ids.length === 0) setCheckingHealth(true)
    else setCheckingHealthId(ids[0])
    try {
      const { checked, removedIds } = await api.checkSkillHealth(ids)
      checked.forEach(updateSkillInList)
      removeSkills(removedIds)
      toast.success(ids.length === 1 ? 'Skill 健康状态已更新' : `已检查 ${checked.length + removedIds.length} 个 Skill`)
    } catch (error) {
      toast.error(String(error))
    } finally {
      setCheckingHealth(false)
      setCheckingHealthId(null)
    }
  }
  const handleDetect = async (scope: SkillScanScope) => {
    setScanSubmitting(true)
    setScanScope(scope)
    const scanId = scanProgress.begin()
    try {
      const result = await api.scanSkillInventory(scanId, scope)
      setScanResult(result)
      setSelectedScanPaths(result.candidates.filter((candidate) => candidate.status === 'new').map((candidate) => candidate.absolute_path))
    } catch (error) {
      if (!String(error).toLowerCase().includes('cancel')) toast.error(t('skills.toast_load_failed', { error: String(error) }))
    } finally {
      scanProgress.finish()
      setScanSubmitting(false)
    }
  }
  const handleAdoptScannedSkills = async () => {
    if (selectedScanPaths.length === 0) return
    setScanSubmitting(true)
    try {
      const independentPaths = (scanResult?.candidates ?? []).filter((candidate) => candidate.status === 'name_conflict' && selectedScanPaths.includes(candidate.absolute_path)).map((candidate) => candidate.absolute_path)
      const adopted = await api.adoptScannedSkills(selectedScanPaths, scanScope, independentPaths)
      adopted.forEach(addSkill)
      setScanResult(null)
      setSelectedScanPaths([])
      toast.success(discoveryCopy.skills.success(adopted.length))
    } catch (error) {
      toast.error(String(error))
    } finally {
      setScanSubmitting(false)
    }
  }
  const startScopedScan = () => {
    const scope: SkillScanScope = selectedScanRoots.length > 0 ? { mode: 'selectedRoots', roots: selectedScanRoots } : { mode: 'allProjects', roots: [] }
    setScanScopeOpen(false)
    void handleDetect(scope)
  }

  return (
    <div className="flex h-full flex-col">
      <div className="flex flex-col gap-3 border-b border-border px-4 py-4 sm:px-6 lg:flex-row lg:items-center lg:justify-between">
        <h1 className="text-2xl font-semibold text-text-primary">{t('skills.title')}</h1>
        <div className="flex flex-wrap gap-2">
          <Button variant="outline" size="sm" onClick={() => setImportOpen(true)}><Upload className="mr-1 h-4 w-4" />{t('skills.import')}</Button>
          <Button variant="outline" size="sm" disabled={skills.length === 0} onClick={async () => {
            const json = await api.exportSkills(skills.map((skill) => skill.id))
            const anchor = document.createElement('a')
            anchor.href = URL.createObjectURL(new Blob([json]))
            anchor.download = 'skills.json'
            anchor.click()
          }}><Download className="mr-1 h-4 w-4" />{t('skills.export')}</Button>
          <Button variant="outline" size="icon" onClick={openScanRoots} disabled={scanRootsLoading} title="管理扫描目录"><Settings2 className="h-4 w-4" /></Button>
          <Button variant="outline" size="sm" onClick={() => void handleDetect({ mode: 'configured', roots: [] })} disabled={scanSubmitting}><FolderSync className={`mr-1 h-4 w-4 ${scanSubmitting ? 'animate-spin' : ''}`} />{t('tools.scan')}</Button>
          <Button variant="outline" size="sm" onClick={() => setScanScopeOpen(true)} disabled={scanSubmitting} title="选择扫描全部固定磁盘或指定项目目录"><HardDrive className="mr-1 h-4 w-4" />扫描项目</Button>
          <Button variant="outline" size="sm" onClick={() => void handleCheckHealth()} disabled={checkingHealth || skills.length === 0}><HeartPulse className={`mr-1 h-4 w-4 ${checkingHealth ? 'animate-pulse' : ''}`} />检查健康</Button>
          <Button size="sm" onClick={() => { setEditingSkill(null); setDialogOpen(true) }}><Plus className="mr-1 h-4 w-4" />{t('skills.add_skill')}</Button>
        </div>
      </div>
      <div className="space-y-3 border-b border-border px-6 py-3">
        <div className="flex flex-col gap-2 sm:flex-row sm:items-center sm:gap-3">
          <div className="relative min-w-0 flex-1 sm:max-w-sm"><Search className="absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-text-muted" /><Input className="w-full pl-9" placeholder={t('skills.search')} value={search} onChange={(event) => setSearch(event.target.value)} /></div>
          <select aria-label="来源筛选" value={sourceFilter} onChange={(event) => setSourceFilter(event.target.value)} className="h-9 w-full rounded-md border border-border bg-bg-base px-3 text-sm text-text-secondary sm:w-auto"><option value="all">{t('skills.all_sources')}</option>{sourceOptions.map((source) => <option key={source} value={source}>{source}</option>)}</select>
          <select aria-label="分组方式" value={groupingMode} onChange={(event) => { setGroupingMode(event.target.value as SkillGroupingMode); setGroupFilter('all') }} className="h-9 w-full rounded-md border border-border bg-bg-base px-3 text-sm text-text-secondary sm:w-auto"><option value="source">按来源分组</option><option value="directory">按目录分组</option><option value="tag">按标签分组</option><option value="category">按类型分组</option></select>
        </div>
        <div className="flex flex-wrap gap-1">
          <GroupButton active={groupFilter === 'all'} label="全部" count={skills.length} onClick={() => setGroupFilter('all')} />
          {groupOptions.map((group) => <GroupButton key={group.key} active={groupFilter === group.key} label={group.label} count={group.count} onClick={() => setGroupFilter(group.key)} />)}
        </div>
      </div>
       <div className="flex-1 overflow-auto p-4 sm:p-6">
        {error && <div className="mb-4 flex items-center justify-between border border-status-error/30 bg-status-error/10 px-3 py-2 text-sm text-status-error"><span>Failed to load skills: {error}</span><Button variant="outline" size="sm" onClick={() => void loadSkills()}>Retry</Button></div>}
        {loading ? <div className="space-y-3">{Array.from({ length: 5 }).map((_, index) => <Skeleton key={index} className="h-16 w-full rounded-lg" />)}</div> : filtered.length === 0 ? (
          <div className="flex h-full flex-col items-center justify-center text-text-muted"><p className="mb-4">{t('skills.empty')}</p><Button onClick={() => { setEditingSkill(null); setDialogOpen(true) }}><Plus className="mr-1 h-4 w-4" />{t('skills.add_skill')}</Button></div>
        ) : <div className="space-y-2">{filtered.map((skill) => (
          <div key={skill.id} className="flex flex-col gap-3 rounded-lg border border-border p-3 sm:p-4 lg:flex-row lg:items-center lg:justify-between">
             <div className="flex min-w-0 items-start gap-3 sm:gap-4"><div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-lg bg-bg-hover">{skill.source_type === 'git' ? <GitBranch className="h-5 w-5 text-brand-primary" /> : <Folder className="h-5 w-5 text-status-success" />}</div><div className="min-w-0 flex-1"><p className="break-words font-medium text-text-primary">{skill.name}</p><p className="break-all text-sm text-text-muted sm:truncate" title={getSkillSourcePath(skill)}>{getSkillSourcePath(skill)}</p><div className="mt-2 flex flex-wrap gap-1">{getSkillBadges(skill).map((badge) => <Badge key={`${skill.id}-${badge}`} variant="outline" className="text-xs">{badge}</Badge>)}<Badge variant="outline" title={skill.health_message} className={healthBadgeClass(skill.source_health)}>{healthLabel(skill.source_health)}</Badge></div></div></div>
             <div className="flex flex-wrap justify-end gap-1 self-stretch lg:shrink-0 lg:self-auto"><Button variant="ghost" size="icon" title="打开目录包" onClick={() => setPackageSkill(skill)}><FileText className="h-4 w-4" /></Button>{skill.source_type === 'git' && <Button variant="ghost" size="icon" onClick={() => void handleSync(skill)} disabled={syncingId === skill.id} title="Synchronize"><RefreshCw className={`h-4 w-4 ${syncingId === skill.id ? 'animate-spin' : ''}`} /></Button>}<Button variant="ghost" size="icon" title={skill.health_message || `检查 ${skill.name} 的健康状态`} onClick={() => void handleCheckHealth([skill.id])} disabled={checkingHealthId === skill.id}><HeartPulse className={`h-4 w-4 ${checkingHealthId === skill.id ? 'animate-pulse' : ''}`} /></Button><Button variant="ghost" size="icon" aria-label={`编辑 Skill ${skill.name}`} onClick={() => { setEditingSkill(skill); setDialogOpen(true) }}><Pencil className="h-4 w-4" /></Button><Button variant="ghost" size="icon" aria-label={`删除 Skill ${skill.name}`} onClick={() => setDeleteTarget(skill)}><Trash2 className="h-4 w-4 text-status-error" /></Button></div>
          </div>
        ))}</div>}
      </div>
      <DiscoveryPreviewDialog open={scanResult !== null} title={discoveryCopy.skills.title} description={discoveryCopy.skills.description} emptyText={discoveryCopy.skills.empty} items={(scanResult?.candidates ?? []).map<DiscoveryPreviewItem>((candidate) => ({ key: candidate.absolute_path, name: candidate.name, description: candidate.description, source: `${candidate.source_root} / ${candidate.source_relative_path}`, preview: candidate.absolute_path, status: candidate.status === 'name_conflict' ? 'new' : candidate.status, message: candidate.status === 'name_conflict' ? '同名 Skill；勾选后将作为独立副本导入。' : candidate.message, tags: candidate.tags }))} warnings={scanResult ? buildScanWarnings(scanResult) : []} selectedKeys={selectedScanPaths} statusLabels={discoveryCopy.status} selectAllLabel={discoveryCopy.selectAll} clearLabel={discoveryCopy.clear} cancelLabel={discoveryCopy.cancel} confirmLabel={discoveryCopy.import} warningsLabel={discoveryCopy.warnings} busy={scanSubmitting} onOpenChange={(open) => { if (!open) { setScanResult(null); setSelectedScanPaths([]); setScanScope({ mode: 'configured', roots: [] }) } }} onSelectedKeysChange={setSelectedScanPaths} onConfirm={() => void handleAdoptScannedSkills()} />
      <ScanProgressDialog progress={scanProgress.progress} cancelling={scanProgress.cancelling} title={i18n.language.toLowerCase().startsWith('zh') ? (scanScope.mode === 'configured' ? '正在扫描技能' : '正在扫描项目 Skill') : (scanScope.mode === 'configured' ? 'Scanning Skills' : 'Scanning Project Skills')} scanningLabel={i18n.language.toLowerCase().startsWith('zh') ? '已检查目录' : 'Directories checked'} cancellingLabel={i18n.language.toLowerCase().startsWith('zh') ? '正在取消' : 'Cancelling'} cancelLabel={i18n.language.toLowerCase().startsWith('zh') ? '取消扫描' : 'Cancel scan'} onCancel={() => void scanProgress.cancel()} />
      <Dialog open={scanRootsOpen} onOpenChange={setScanRootsOpen}><DialogContent className="max-w-2xl"><DialogHeader><DialogTitle>技能扫描目录</DialogTitle></DialogHeader><div className="space-y-3"><p className="text-sm text-text-secondary">可添加用户级 Skill 集合或任意项目根目录。扫描会识别项目内 .agents、.claude、.codex、.cursor、.github 等目录下的 SKILL.md，并在预览确认后采纳。</p>{scanRoots.map((root, index) => <div key={`${index}-${root}`} className="flex items-center gap-2"><Input value={root} onChange={(event) => setScanRoots((roots) => roots.map((item, rootIndex) => rootIndex === index ? event.target.value : item))} placeholder="C:\\Users\\you\\.agents\\skills" /><Button variant="ghost" size="icon" title="移除目录" onClick={() => setScanRoots((roots) => roots.filter((_, rootIndex) => rootIndex !== index))}><X className="h-4 w-4 text-status-error" /></Button></div>)}<div className="flex flex-wrap gap-2"><Button variant="outline" size="sm" onClick={() => void chooseDirectory((selected) => setScanRoots((roots) => roots.some((root) => root.trim().toLowerCase() === selected.trim().toLowerCase()) ? roots : [...roots, selected]))}><FolderOpen className="mr-1 h-4 w-4" />选择项目目录</Button><Button variant="outline" size="sm" onClick={() => setScanRoots((roots) => [...roots, ''])}><Plus className="mr-1 h-4 w-4" />手动添加目录</Button></div></div><DialogFooter><Button variant="outline" onClick={() => setScanRootsOpen(false)} disabled={scanRootsLoading}>{t('common.cancel')}</Button><Button onClick={() => void saveScanRoots()} disabled={scanRootsLoading}><Save className="mr-1 h-4 w-4" />{t('common.save')}</Button></DialogFooter></DialogContent></Dialog>
      <Dialog open={scanScopeOpen} onOpenChange={setScanScopeOpen}><DialogContent className="max-w-xl"><DialogHeader><DialogTitle>选择项目扫描范围</DialogTitle></DialogHeader><div className="space-y-3"><p className="text-sm text-text-secondary">未选择项目目录时，将枚举本机固定磁盘。选择目录后，只扫描这些目录及其项目级 Skill 配置。</p><div className="space-y-2">{selectedScanRoots.map((root) => <div key={root} className="flex items-center gap-2"><Input value={root} readOnly /><Button variant="ghost" size="icon" title="移除目录" onClick={() => setSelectedScanRoots((roots) => roots.filter((item) => item !== root))}><X className="h-4 w-4 text-status-error" /></Button></div>)}</div><Button type="button" variant="outline" size="sm" onClick={() => void chooseDirectory((selected) => setSelectedScanRoots((roots) => roots.some((root) => root.toLowerCase() === selected.toLowerCase()) ? roots : [...roots, selected]))}><FolderOpen className="mr-1 h-4 w-4" />选择项目目录</Button></div><DialogFooter><Button variant="outline" onClick={() => setScanScopeOpen(false)}>{t('common.cancel')}</Button><Button onClick={startScopedScan}><HardDrive className="mr-1 h-4 w-4" />{selectedScanRoots.length > 0 ? `扫描 ${selectedScanRoots.length} 个目录` : '扫描全部固定磁盘'}</Button></DialogFooter></DialogContent></Dialog>
      <AddSkillDialog open={dialogOpen} onClose={() => { setDialogOpen(false); setEditingSkill(null) }} onSubmit={editingSkill ? handleEdit : handleAdd} editingSkill={editingSkill} />
      <JsonImportPreviewDialog open={importOpen} title={t('skills.import')} description={i18n.language.toLowerCase().startsWith('zh') ? '选择 JSON 文件后先检查内容，再选择要导入的技能。确认时整批提交，失败会全部回滚。' : 'Choose a JSON file to review its contents before importing. The selected batch is committed atomically.'} emptyText={i18n.language.toLowerCase().startsWith('zh') ? '文件中没有可导入的技能' : 'No importable Skills in this file'} preview={api.previewSkillImport} commit={api.importSkills} onImported={(imported) => { imported.forEach(addSkill); toast.success(t('skills.import_success', { count: imported.length })) }} onOpenChange={setImportOpen} />
      <Dialog open={!!deleteTarget} onOpenChange={() => setDeleteTarget(null)}><DialogContent><DialogHeader><DialogTitle>{t('skills.delete_skill')}</DialogTitle></DialogHeader><p className="text-sm text-text-secondary">{t('skills.delete_confirm', { name: deleteTarget?.name })}</p><DialogFooter><Button variant="outline" onClick={() => setDeleteTarget(null)}>{t('common.cancel')}</Button><Button variant="destructive" onClick={() => void handleDelete()}>{t('common.delete')}</Button></DialogFooter></DialogContent></Dialog>
      <SkillPackageDialog skill={packageSkill} onClose={() => setPackageSkill(null)} onSkillUpdated={updateSkillInList} />
    </div>
  )
}

function GroupButton({ active, label, count, onClick }: { active: boolean; label: string; count: number; onClick: () => void }) {
  return <button type="button" onClick={onClick} className={cn('rounded-md px-3 py-1 text-xs font-medium transition-colors', active ? 'bg-brand-primary/10 text-brand-primary' : 'text-text-secondary hover:bg-bg-hover hover:text-text-primary')}>{label}<span className="ml-1 text-[11px] opacity-70">{count}</span></button>
}
function buildScanWarnings(scan: SkillScanResult) {
  const summary = `已检查 ${scan.scanned_directories} 个目录，发现 ${scan.candidates.length} 个 Skill，扫描范围：${scan.roots.join('、') || '无'}`
  return scan.complete ? [summary, ...scan.warnings] : [`扫描结果不完整。${summary}`, ...scan.warnings]
}
function healthLabel(health: string) {
  if (health === 'ok') return '正常'
  if (health === 'missing') return '缺失'
  if (health === 'stale') return '需同步'
  if (health === 'error') return '异常'
  return '未检查'
}
function healthBadgeClass(health: string) {
  if (health === 'ok') return 'border-status-success/40 text-status-success'
  if (health === 'missing' || health === 'error') return 'border-status-error/40 text-status-error'
  if (health === 'stale') return 'border-status-warning/40 text-status-warning'
  return 'text-text-muted'
}
function getSkillSourcePath(skill: Skill) {
  if (skill.source_root) return `${skill.source_root}${skill.source_relative_path ? `/${skill.source_relative_path}` : ''}`
  return skill.source_url || skill.central_path || skill.description || ''
}
function getSkillBadges(skill: Skill) {
  const badges: string[] = []
  const sourceTypeBadge = skill.source_root || skill.source_type === 'central' ? '中央技能库' : skill.source_type === 'git' ? 'Git' : '本地'
  const sourceBadge = getSkillSource(skill)
  const categoryBadge = getSkillCategoryLabel(getSkillCategory(skill))
  for (const badge of [sourceTypeBadge, sourceBadge, categoryBadge, ...(skill.tags?.slice(0, 3) ?? []), ...(skill.independent_copy ? ['独立副本'] : [])]) {
    if (badge && !badges.includes(badge)) badges.push(badge)
  }
  return badges
}
function getSkillSource(skill: Skill) {
  if (skill.source_root) return getPathLabel(skill.source_root)
  const path = skill.central_path.toLowerCase()
  if (path.includes('\\.claude\\skills') || path.includes('/.claude/skills')) return 'Claude'
  if (path.includes('\\.agents\\skills') || path.includes('/.agents/skills')) return 'Agents'
  if (path.includes('\\.wanlaicode\\skills') || path.includes('/.wanlaicode/skills')) return 'WanlaiCode'
  return skill.source_type === 'git' ? 'Git' : '本地'
}
function getPathLabel(path: string) {
  const normalized = path.replace(/\\/g, '/').toLowerCase()
  const known = [['/.cursor/skills', 'Cursor'], ['/.claude/skills', 'Claude'], ['/.agents/skills', 'Agents'], ['/.wanlaicode/skills', 'WanlaiCode'], ['/.codex/skills', 'Codex'], ['/.config/opencode/skills', 'OpenCode']] as const
  const match = known.find(([suffix]) => normalized.endsWith(suffix))
  if (match) return match[1]
  const parts = path.split(/[\\/]+/).filter(Boolean)
  return parts[parts.length - 2] || parts[parts.length - 1] || path
}
function getSkillCategory(skill: Skill): SkillCategory {
  const haystack = [skill.name, skill.description, ...(skill.tags ?? []), skill.central_path].filter(Boolean).join(' ').toLowerCase()
  if (/(review|reviewer|pr|code review)/.test(haystack)) return 'review'
  if (/(ui|ux|design|frontend|figma)/.test(haystack)) return 'ui'
  if (/(resume|salary|career|interview|job)/.test(haystack)) return 'career'
  if (/(git|github|branch|commit|repo)/.test(haystack)) return 'git'
  if (/(write|writer|docs|document|summary|novel)/.test(haystack)) return 'writing'
  return 'general'
}
function getSkillCategoryLabel(category: SkillCategory) {
  if (category === 'review') return '评审'
  if (category === 'ui') return 'UI/设计'
  if (category === 'career') return '求职/职业'
  if (category === 'git') return 'Git/仓库'
  if (category === 'writing') return '文档/写作'
  return '通用'
}
function getSkillGroupKey(skill: Skill, mode: SkillGroupingMode) {
  if (mode === 'source') return `source:${getSkillSource(skill)}`
  if (mode === 'directory') return `directory:${getSkillDirectoryGroup(skill)}`
  if (mode === 'tag') return `tag:${getPrimarySkillTag(skill)}`
  return `category:${getSkillCategory(skill)}`
}
function buildSkillGroupOptions(skills: Skill[], mode: SkillGroupingMode) {
  const groups = new Map<string, { key: string; label: string; count: number }>()
  for (const skill of skills) {
    const key = getSkillGroupKey(skill, mode)
    const label = mode === 'source' ? getSkillSource(skill) : mode === 'directory' ? getSkillDirectoryGroup(skill) : mode === 'tag' ? getPrimarySkillTag(skill) : getSkillCategoryLabel(getSkillCategory(skill))
    const current = groups.get(key)
    if (current) current.count += 1
    else groups.set(key, { key, label, count: 1 })
  }
  return Array.from(groups.values()).sort((a, b) => b.count - a.count || a.label.localeCompare(b.label))
}
function getSkillDirectoryGroup(skill: Skill) {
  const parts = (skill.central_path || skill.target_path || '').split(/[\\/]+/).filter(Boolean)
  return parts.length >= 2 ? parts[parts.length - 2] : parts[0] || '未分组'
}
function getPrimarySkillTag(skill: Skill) {
  return skill.tags?.find((tag) => tag.trim())?.trim() || getSkillCategoryLabel(getSkillCategory(skill))
}
