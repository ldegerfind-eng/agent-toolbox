import { useEffect, useMemo, useState } from 'react'
import { useNavigate, useSearchParams } from 'react-router-dom'
import { useTranslation } from 'react-i18next'
import { Plus, Search, Library, Upload, Download, FolderPlus, FolderSync, Trash2 } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Skeleton } from '@/components/ui/skeleton'
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select'
import {
  Dialog,
  DialogContent,
  DialogHeader,
  DialogTitle,
  DialogFooter,
} from '@/components/ui/dialog'
import { toast } from 'sonner'
import { cn } from '@/lib/utils'
import { useTools, useToolActions } from '../hooks/useTools'
import type { Tool, ToolGroup, CreateToolPayload, InstallMethod } from '../types'
import * as api from '../services/toolsApi'
import ToolCard from '../components/ToolCard'
import AddToolDialog from '../components/AddToolDialog'
import { ImportDialog, ExportDialog } from '../components/ImportExport'
import PresetLibrary from '../components/PresetLibrary'
import { getToolMetadata } from '../constants/toolMetadata'
import { buildPresetImportPayload } from '../utils/presetImport'
import DiscoveryPreviewDialog, { type DiscoveryPreviewItem } from '@/features/discovery/components/DiscoveryPreviewDialog'
import { getDiscoveryCopy } from '@/features/discovery/copy'
import ScanProgressDialog from '@/features/discovery/components/ScanProgressDialog'
import { useScanProgress } from '@/features/discovery/hooks/useScanProgress'

const CATEGORIES = ['all', 'editor', 'terminal', 'assistant', 'manager', 'other'] as const

interface ToolScanCandidate extends api.DiscoveredTool {
  key: string
  status: 'new' | 'update' | 'managed'
  existingId?: string
}

export default function ToolsPage() {
  const { t, i18n } = useTranslation()
  const discoveryCopy = getDiscoveryCopy(i18n.language)
  const scanProgress = useScanProgress('tools')
  const navigate = useNavigate()
  const [searchParams, setSearchParams] = useSearchParams()
  const { tools, loading, error, loadTools } = useTools()
  const { add, remove, install, uninstall, launch, update, acting } = useToolActions()
  const [search, setSearch] = useState(searchParams.get('search') ?? '')
  const [category, setCategory] = useState<string>(searchParams.get('category') ?? 'all')
  const [statusFilter, setStatusFilter] = useState<string>(searchParams.get('status') ?? 'all')
  const [sortBy, setSortBy] = useState<string>(searchParams.get('sort') ?? 'name')
  const [dialogOpen, setDialogOpen] = useState(false)
  const [presetOpen, setPresetOpen] = useState(false)
  const [importOpen, setImportOpen] = useState(false)
  const [exportOpen, setExportOpen] = useState(false)
  const [deleteTarget, setDeleteTarget] = useState<Tool | null>(null)
  const [editingTool, setEditingTool] = useState<Tool | null>(null)
  const [groups, setGroups] = useState<ToolGroup[]>([])
  const [groupId, setGroupId] = useState(searchParams.get('group') ?? 'all')
  const [newGroupName, setNewGroupName] = useState('')
  const [createGroupOpen, setCreateGroupOpen] = useState(false)
  const [scanning, setScanning] = useState(false)
  const [scanCandidates, setScanCandidates] = useState<ToolScanCandidate[] | null>(null)
  const [selectedScanKeys, setSelectedScanKeys] = useState<string[]>([])
  const [importingScan, setImportingScan] = useState(false)
  const [presetImporting, setPresetImporting] = useState(false)

  useEffect(() => {
    loadTools()
    api.getToolGroups().then(setGroups).catch((error) => toast.error(t('tools.group_toast_load_failed', { error })))
  }, [loadTools, t])

  const filterParams = useMemo(() => {
    const next = new URLSearchParams()
    if (search) next.set('search', search)
    if (category !== 'all') next.set('category', category)
    if (statusFilter !== 'all') next.set('status', statusFilter)
    if (sortBy !== 'name') next.set('sort', sortBy)
    if (groupId !== 'all') next.set('group', groupId)
    return next
  }, [search, category, statusFilter, sortBy, groupId])

  useEffect(() => {
    setSearchParams(filterParams, { replace: true })
  }, [filterParams, setSearchParams])

  const locationQuery = (() => {
    const value = filterParams.toString()
    return value ? `?${value}` : ''
  })()

  const handleGroupFilterChange = (value: string) => {
    if (value.startsWith('category:')) {
      setCategory(value.slice('category:'.length))
      setGroupId('all')
      return
    }
    setGroupId(value)
  }

  const groupFilterValue = groupId !== 'all' ? groupId : category !== 'all' ? `category:${category}` : 'all'
  const selectedGroup = groups.find((group) => group.id === groupId)

  const filtered = tools
    .filter(
      (tool) =>
        (category === 'all' || tool.category === category) &&
        (groupId === 'all' || tool.group_id === groupId) &&
        (statusFilter === 'all' || (statusFilter === 'installed' ? tool.status === 'installed' : tool.status !== 'installed')) &&
        (tool.name.toLowerCase().includes(search.toLowerCase()) ||
        tool.description?.toLowerCase().includes(search.toLowerCase()) ||
        tool.tags?.some((tag) => tag.toLowerCase().includes(search.toLowerCase()))),
    )
    .sort((a, b) => {
      if (sortBy === 'status') return a.status === 'installed' ? -1 : 1
      if (sortBy === 'recent') return b.updated_at.localeCompare(a.updated_at)
      return a.name.localeCompare(b.name)
    })

  const handleAdd = async (payload: CreateToolPayload) => {
    if (editingTool) {
      await update(editingTool.id, payload)
      setEditingTool(null)
    } else {
      await add(payload)
    }
  }

  const handleEdit = (tool: Tool) => {
    setEditingTool(tool)
    setDialogOpen(true)
  }

  const handleAddGroup = async () => {
    const name = newGroupName.trim()
    if (!name) return
    try {
      const group = await api.addToolGroup(name)
      setGroups((current) => [...current, group])
      setGroupId(group.id)
      setCategory('all')
      setNewGroupName('')
      setCreateGroupOpen(false)
      toast.success(t('tools.group_toast_added', { name: group.name }))
    } catch (error) {
      toast.error(t('tools.group_toast_add_failed', { error: String(error) }))
    }
  }

  const handleDeleteGroup = async (group: ToolGroup) => {
    if (!window.confirm(`确定要删除分组“${group.name}”？分组内工具不会被删除。`)) return
    try {
      await api.deleteToolGroup(group.id)
      setGroups((current) => current.filter((item) => item.id !== group.id))
      if (groupId === group.id) setGroupId('all')
      await loadTools()
      toast.success(t('tools.group_toast_deleted', { name: group.name }))
    } catch (error) {
      toast.error(t('tools.group_toast_delete_failed', { error: String(error) }))
    }
  }

  const handleScan = async () => {
    setScanning(true)
    const scanId = scanProgress.begin()
    try {
      const scanRequest = api.scanAgents(scanId)
      await api.detectTools()
      const [found, currentTools] = await Promise.all([scanRequest, api.getToolList()])
      const existing = new Map(currentTools.map((tool) => [tool.name.toLowerCase(), tool]))
      const candidates = found.map<ToolScanCandidate>((tool) => {
        const current = existing.get(tool.name.toLowerCase())
        const status = !current
          ? 'new'
          : current.status !== 'installed' || current.install_path !== tool.install_path
            ? 'update'
            : 'managed'
        return {
          ...tool,
          key: tool.exe_path || `${tool.name}::${tool.install_path}`,
          status,
          existingId: current?.id,
        }
      })
      setScanCandidates(candidates)
      setSelectedScanKeys(candidates.filter((candidate) => candidate.status !== 'managed').map((candidate) => candidate.key))
      await loadTools()
    } catch (error) {
      if (!String(error).toLowerCase().includes('cancel')) toast.error(t('tools.scan_failed', { error: String(error) }))
    } finally {
      scanProgress.finish()
      setScanning(false)
    }
  }

  const handleImportScannedTools = async () => {
    if (!scanCandidates || selectedScanKeys.length === 0) return
    setImportingScan(true)
    try {
      const selected = scanCandidates.filter((item) => selectedScanKeys.includes(item.key))
      const adopted = await api.adoptDiscoveredTools(selected.map((candidate) => {
        const metadata = getToolMetadata(candidate.name)
        return {
          existing_id: candidate.existingId,
          install_path: candidate.install_path,
          payload: {
            name: candidate.name,
            description: metadata?.description,
            category: metadata?.category || 'other',
            homepage: metadata?.homepage,
            icon_value: metadata?.icon_value,
            executable: candidate.executable,
            executable_path: candidate.exe_path || undefined,
            install_methods: [{ id: 'm1', platform: 'win32', type: 'manual', config: {} } as InstallMethod],
            detect_paths: [candidate.exe_path || candidate.install_path],
            tags: metadata?.tags,
          },
        }
      }))
      await loadTools()
      setScanCandidates(null)
      setSelectedScanKeys([])
      toast.success(discoveryCopy.tools.success(adopted.length))
    } catch (error) {
      toast.error(t('tools.scan_failed', { error: String(error) }))
    } finally {
      setImportingScan(false)
    }
  }

  const handleDelete = async () => {
    if (!deleteTarget) return
    await remove(deleteTarget.id)
    setDeleteTarget(null)
  }

  const handlePresetImport = async (presets: Tool[]) => {
    const existingNames = new Set(tools.map((tool) => tool.name.toLowerCase()))
    const importablePresets = presets.filter((preset) => !existingNames.has(preset.name.toLowerCase()))
    if (importablePresets.length === 0) return

    setPresetImporting(true)
    const scanId = scanProgress.begin()
    try {
      const discoveries = await api.scanAgentPresets(
        importablePresets.map((preset) => preset.name),
        scanId,
      )
      const discoveryByName = new Map(
        discoveries.map((tool) => [tool.name.toLowerCase(), tool]),
      )

      const payloads = importablePresets.map((preset) => {
        const discovered = discoveryByName.get(preset.name.toLowerCase())
        return buildPresetImportPayload(preset, discovered)
      })
      await api.importToolPreset(JSON.stringify(payloads), payloads.map((_, index) => index))

      await loadTools()
      toast.success(t('tools.toast_imported', { count: importablePresets.length }))
    } catch (error) {
      await loadTools()
      if (!String(error).toLowerCase().includes('cancel')) {
        toast.error(t('tools.toast_import_failed', { error: String(error) }))
      }
      throw error
    } finally {
      scanProgress.finish()
      setPresetImporting(false)
    }
  }

  return (
    <div className="flex h-full flex-col">
      <div className="flex items-center justify-between border-b border-border px-6 py-4">
        <h1 className="text-2xl font-semibold text-text-primary">{t('tools.title')}</h1>
        <div className="flex gap-2">
          <Button variant="outline" size="sm" onClick={() => setPresetOpen(true)} disabled={presetImporting}>
            <Library className="mr-1 h-4 w-4" />
            {t('tools.preset')}
          </Button>
          <Button variant="outline" size="sm" onClick={() => setImportOpen(true)}>
            <Upload className="mr-1 h-4 w-4" />
            {t('tools.import')}
          </Button>
          <Button variant="outline" size="sm" onClick={() => tools.length > 0 && setExportOpen(true)} disabled={tools.length === 0}>
            <Download className="mr-1 h-4 w-4" />
            {t('tools.export')}
          </Button>
          <Button variant="outline" size="sm" onClick={handleScan} disabled={acting || scanning || presetImporting}>
            <FolderSync className={`mr-1 h-4 w-4 ${scanning ? 'animate-spin' : ''}`} />
            {t('tools.scan')}
          </Button>
          <Button
            size="sm"
            onClick={() => {
              setEditingTool(null)
              setDialogOpen(true)
            }}
          >
            <Plus className="mr-1 h-4 w-4" />
            {t('tools.add_tool')}
          </Button>
          <Button
            size="sm"
            variant="destructive"
            onClick={async () => {
              if (!window.confirm('确定要清空全部工具？此操作不可恢复。')) return
              try {
                await api.deleteAllTools()
                await loadTools()
                toast.success('已清空')
              } catch (e) { toast.error(String(e)) }
            }}
          >
            <Trash2 className="mr-1 h-4 w-4" />
          </Button>
        </div>
      </div>

      <div className="flex items-center gap-4 border-b border-border px-6 py-2">
        <div className="relative max-w-sm flex-1">
          <Search className="absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-text-muted" />
          <Input
            className="pl-9"
            placeholder={t('tools.search')}
            value={search}
            onChange={(e: React.ChangeEvent<HTMLInputElement>) => setSearch(e.target.value)}
            data-search-input="tools"
          />
        </div>
        <div className="flex gap-1">
          {CATEGORIES.map((cat) => (
            <button
              key={cat}
              onClick={() => {
                setCategory(cat)
                setGroupId('all')
              }}
              className={cn(
                'rounded-md px-3 py-1 text-xs font-medium transition-colors',
                category === cat
                  ? 'bg-brand-primary/10 text-brand-primary'
                  : 'text-text-secondary hover:bg-bg-hover hover:text-text-primary',
              )}
            >
              {cat === 'all' ? t('tools.categories.all') : t(`tools.categories.${cat}` as never)}
            </button>
          ))}
        </div>
        <div className="flex gap-1 border-l border-border pl-3">
          {(['all', 'installed', 'not_installed'] as const).map((s) => (
            <button
              key={s}
              onClick={() => setStatusFilter(s)}
              className={cn(
                'rounded-md px-3 py-1 text-xs font-medium transition-colors',
                statusFilter === s
                  ? 'bg-brand-primary/10 text-brand-primary'
                  : 'text-text-secondary hover:bg-bg-hover hover:text-text-primary',
              )}
            >
              {s === 'all' ? t('common.all') : s === 'installed' ? t('tools.installed') : t('tools.not_installed')}
            </button>
          ))}
        </div>
        <div className="flex items-center gap-1">
          <Select value={groupFilterValue} onValueChange={handleGroupFilterChange}>
            <SelectTrigger className="h-8 w-40"><SelectValue placeholder={t('tools.all_groups')} /></SelectTrigger>
            <SelectContent>
              <SelectItem value="all">{t('tools.all_groups')}</SelectItem>
              {CATEGORIES.filter((item) => item !== 'all').map((cat) => (
                <SelectItem key={`category:${cat}`} value={`category:${cat}`}>
                  {t(`tools.categories.${cat}` as never)}
                </SelectItem>
              ))}
              {groups.map((group) => <SelectItem key={group.id} value={group.id}>{group.name}</SelectItem>)}
            </SelectContent>
          </Select>
          <Button variant="outline" size="icon" className="h-8 w-8" onClick={() => setCreateGroupOpen(true)} title="新建分组">
            <FolderPlus className="h-4 w-4" />
          </Button>
          <Button variant="outline" size="icon" className="h-8 w-8" onClick={() => selectedGroup && handleDeleteGroup(selectedGroup)} disabled={!selectedGroup} title="删除当前分组">
            <Trash2 className="h-4 w-4" />
          </Button>
        </div>
        <div className="ml-auto">
          <select
            value={sortBy}
            onChange={(e) => setSortBy(e.target.value)}
            className="rounded-md border border-border bg-bg-base px-2 py-1 text-xs text-text-secondary"
          >
            <option value="name">{t('tools.sort_name')}</option>
            <option value="status">{t('tools.sort_status')}</option>
            <option value="recent">{t('tools.sort_recent')}</option>
          </select>
        </div>
      </div>
      <div className="flex-1 overflow-auto p-6">
        {error && (
          <div className="mb-4 flex items-center justify-between border border-status-error/30 bg-status-error/10 px-3 py-2 text-sm text-status-error">
            <span>{t('tools.toast_load_failed', { error })}</span>
            <Button variant="outline" size="sm" onClick={() => void loadTools()}>{t('common.retry')}</Button>
          </div>
        )}
        {loading ? (
          <div className="grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4">
            {Array.from({ length: 8 }).map((_, i) => (
              <Skeleton key={i} className="h-40 rounded-xl" />
            ))}
          </div>
        ) : filtered.length === 0 ? (
          <div className="flex h-full flex-col items-center justify-center text-text-muted">
            <p className="mb-4">{t('tools.empty')}</p>
            <Button
              onClick={() => {
                setEditingTool(null)
                setDialogOpen(true)
              }}
            >
              <Plus className="mr-1 h-4 w-4" />
              {t('tools.add_tool')}
            </Button>
          </div>
        ) : (
          <div className="grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4">
            {filtered.map((tool) => (
              <div key={tool.id} onClick={() => navigate(`/tools/${tool.id}${locationQuery}`)} className="cursor-pointer">
                <ToolCard
                  tool={tool}
                  groups={groups}
                  onInstall={install}
                  onUninstall={uninstall}
                  onLaunch={launch}
                  onEdit={handleEdit}
                  onDelete={(id) => {
                    const target = tools.find((t) => t.id === id)
                    if (target) setDeleteTarget(target)
                  }}
                />
              </div>
            ))}
          </div>
        )}
      </div>

      <AddToolDialog
        open={dialogOpen}
        onClose={() => {
          setDialogOpen(false)
          setEditingTool(null)
        }}
        onSubmit={handleAdd}
        editingTool={editingTool}
        groups={groups}
      />

      <Dialog open={createGroupOpen} onOpenChange={setCreateGroupOpen}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>新建分组</DialogTitle>
          </DialogHeader>
          <div className="space-y-2">
            <Input
              autoFocus
              placeholder="输入分组名称"
              value={newGroupName}
              onChange={(event) => setNewGroupName(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === 'Enter') {
                  event.preventDefault()
                  void handleAddGroup()
                }
              }}
            />
          </div>
          <DialogFooter>
            <Button variant="outline" onClick={() => setCreateGroupOpen(false)}>{t('common.cancel')}</Button>
            <Button onClick={handleAddGroup} disabled={!newGroupName.trim()}>创建</Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <PresetLibrary
        open={presetOpen}
        onClose={() => setPresetOpen(false)}
        onImport={handlePresetImport}
        existingTools={tools}
      />

      <Dialog open={!!deleteTarget} onOpenChange={() => setDeleteTarget(null)}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>{t('tools.delete_title')}</DialogTitle>
          </DialogHeader>
          <p className="text-sm text-text-secondary">
            {t('tools.delete_confirm', { name: deleteTarget?.name })}
          </p>
          <DialogFooter>
            <Button variant="outline" onClick={() => setDeleteTarget(null)}>{t('common.cancel')}</Button>
            <Button variant="destructive" onClick={handleDelete}>{t('common.delete')}</Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <ImportDialog open={importOpen} onClose={() => setImportOpen(false)} />

      <ExportDialog open={exportOpen} onClose={() => setExportOpen(false)} tools={tools} />

      <DiscoveryPreviewDialog
        open={scanCandidates !== null}
        title={discoveryCopy.tools.title}
        description={discoveryCopy.tools.description}
        emptyText={discoveryCopy.tools.empty}
        items={(scanCandidates ?? []).map<DiscoveryPreviewItem>((candidate) => {
          const metadata = getToolMetadata(candidate.name)
          return {
            key: candidate.key,
            name: candidate.name,
            description: metadata?.description,
            source: candidate.install_path,
            preview: candidate.exe_path || candidate.executable,
            status: candidate.status,
            tags: metadata?.tags,
          }
        })}
        selectedKeys={selectedScanKeys}
        statusLabels={discoveryCopy.status}
        selectAllLabel={discoveryCopy.selectAll}
        clearLabel={discoveryCopy.clear}
        cancelLabel={discoveryCopy.cancel}
        confirmLabel={discoveryCopy.import}
        warningsLabel={discoveryCopy.warnings}
        busy={importingScan}
        onOpenChange={(open) => {
          if (!open) {
            setScanCandidates(null)
            setSelectedScanKeys([])
          }
        }}
        onSelectedKeysChange={setSelectedScanKeys}
        onConfirm={() => void handleImportScannedTools()}
      />
      <ScanProgressDialog
        progress={scanProgress.progress}
        cancelling={scanProgress.cancelling}
        title={i18n.language.toLowerCase().startsWith('zh') ? '正在扫描软件' : 'Scanning software'}
        scanningLabel={i18n.language.toLowerCase().startsWith('zh') ? '已检查目录' : 'Directories checked'}
        cancellingLabel={i18n.language.toLowerCase().startsWith('zh') ? '正在取消' : 'Cancelling'}
        cancelLabel={i18n.language.toLowerCase().startsWith('zh') ? '取消扫描' : 'Cancel scan'}
        onCancel={() => void scanProgress.cancel()}
      />
    </div>
  )
}
