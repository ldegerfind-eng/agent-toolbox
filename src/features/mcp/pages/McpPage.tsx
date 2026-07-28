import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { Plus, Search, Upload, Download, Pencil, Trash2, Terminal, Globe, Radio, CircleCheck, LoaderCircle, FolderSync, Save, Settings2, X } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Badge } from '@/components/ui/badge'
import { Skeleton } from '@/components/ui/skeleton'
import { Dialog, DialogContent, DialogHeader, DialogTitle, DialogFooter } from '@/components/ui/dialog'
import { toast } from 'sonner'
import { useMcpStore } from '../stores/mcpsStore'
import type { McpServer, CreateMcpPayload, McpScanResult } from '../types'
import * as api from '../services/mcpsApi'
import AddMcpDialog from '../components/AddMcpDialog'
import DiscoveryPreviewDialog, { type DiscoveryPreviewItem } from '@/features/discovery/components/DiscoveryPreviewDialog'
import { getDiscoveryCopy } from '@/features/discovery/copy'
import JsonImportPreviewDialog from '@/features/discovery/components/JsonImportPreviewDialog'
import ScanProgressDialog from '@/features/discovery/components/ScanProgressDialog'
import { useScanProgress } from '@/features/discovery/hooks/useScanProgress'

const TYPE_ICONS: Record<string, any> = { stdio: Terminal, http: Globe, sse: Radio }

export default function McpPage() {
  const { t, i18n } = useTranslation()
  const discoveryCopy = getDiscoveryCopy(i18n.language)
  const scanProgress = useScanProgress('mcp')
  const scanRootCopy = i18n.language.toLowerCase().startsWith('zh')
    ? {
        manage: '管理扫描目录',
        title: 'MCP 扫描目录',
        description: '扫描会递归查找文件名包含 mcp 的 JSON 配置（以及 Claude Desktop 配置），并提取其中的 mcpServers。每个目录都是独立来源，可按需添加或移除。',
        placeholder: 'C:\\Users\\you\\.cursor',
        remove: '移除目录',
        add: '添加目录',
        saved: '扫描目录已保存',
      }
    : {
        manage: 'Manage scan directories',
        title: 'MCP scan directories',
        description: 'Scanning recursively finds MCP-named JSON files (plus the Claude Desktop config) and extracts their mcpServers entries. Add or remove sources as needed.',
        placeholder: 'C:\\Users\\you\\.cursor',
        remove: 'Remove directory',
        add: 'Add directory',
        saved: 'Scan directories saved',
      }
  const { mcps, loading, error, loadMcps, addMcp, removeMcp, updateMcpInList } = useMcpStore()
  const [search, setSearch] = useState('')
  const [dialogOpen, setDialogOpen] = useState(false)
  const [editingMcp, setEditingMcp] = useState<McpServer | null>(null)
  const [importOpen, setImportOpen] = useState(false)
  const [deleteTarget, setDeleteTarget] = useState<McpServer | null>(null)
  const [testingId, setTestingId] = useState<string | null>(null)
  const [testResults, setTestResults] = useState<Record<string, api.McpTestResult>>({})
  const [scanResult, setScanResult] = useState<McpScanResult | null>(null)
  const [selectedScanKeys, setSelectedScanKeys] = useState<string[]>([])
  const [scanSubmitting, setScanSubmitting] = useState(false)
  const [scanRootsOpen, setScanRootsOpen] = useState(false)
  const [scanRoots, setScanRoots] = useState<string[]>([])
  const [scanRootsLoading, setScanRootsLoading] = useState(false)

  useEffect(() => { loadMcps() }, [loadMcps])

  const filtered = mcps.filter((m) =>
    m.name.toLowerCase().includes(search.toLowerCase()) ||
    m.description?.toLowerCase().includes(search.toLowerCase()) ||
    m.tags?.some((tg) => tg.toLowerCase().includes(search.toLowerCase()))
  )

  const handleAdd = async (payload: CreateMcpPayload) => {
    try {
      const m = await api.addMcp(payload)
      addMcp(m)
      toast.success(t('mcp.toast_added'))
    } catch (error) {
      toast.error(t('mcp.toast_add_failed', { error: String(error) }))
      throw error
    }
  }
  const handleEdit = async (payload: CreateMcpPayload) => {
    if (!editingMcp) return
    try {
      const u = await api.updateMcp(editingMcp.id, payload)
      updateMcpInList(u)
      toast.success(t('mcp.toast_updated'))
    } catch (error) {
      toast.error(t('mcp.toast_update_failed', { error: String(error) }))
      throw error
    }
  }
  const handleDelete = async () => {
    if (!deleteTarget) return
    try {
      await api.deleteMcp(deleteTarget.id)
      removeMcp(deleteTarget.id)
      setDeleteTarget(null)
      toast.success(t('mcp.toast_deleted'))
    } catch (error) {
      toast.error(t('mcp.toast_delete_failed', { error: String(error) }))
    }
  }
  const handleTest = async (mcp: McpServer) => {
    setTestingId(mcp.id)
    try {
      const result = await api.testMcpConnection(mcp.id)
      setTestResults((results) => ({ ...results, [mcp.id]: result }))
      if (result.ok) toast.success(result.message)
      else toast.error(result.message)
    } catch (error) {
      toast.error(`Connection test failed: ${error}`)
    } finally {
      setTestingId(null)
    }
  }

  const openScanRoots = async () => {
    setScanRootsLoading(true)
    try {
      setScanRoots(await api.getMcpScanRoots())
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
      const roots = await api.saveMcpScanRoots(scanRoots)
      setScanRoots(roots)
      setScanRootsOpen(false)
      toast.success(scanRootCopy.saved)
    } catch (error) {
      toast.error(String(error))
    } finally {
      setScanRootsLoading(false)
    }
  }

  const updateScanRoot = (index: number, value: string) => {
    setScanRoots((roots) => roots.map((root, rootIndex) => rootIndex === index ? value : root))
  }

  const handleDetect = async () => {
    setScanSubmitting(true)
    const scanId = scanProgress.begin()
    try {
      const result = await api.scanMcpInventory(scanId)
      setScanResult(result)
      setSelectedScanKeys(result.candidates.filter((candidate) => candidate.status === 'new').map((candidate) => candidate.key))
    } catch (error) {
      if (!String(error).toLowerCase().includes('cancel')) toast.error(t('mcp.toast_load_failed', { error: String(error) }))
    } finally {
      scanProgress.finish()
      setScanSubmitting(false)
    }
  }

  const handleImportScanned = async () => {
    if (selectedScanKeys.length === 0) return
    setScanSubmitting(true)
    try {
      const imported = await api.adoptScannedMcps(selectedScanKeys)
      imported.forEach(addMcp)
      setScanResult(null)
      setSelectedScanKeys([])
      toast.success(discoveryCopy.mcp.success(imported.length))
    } catch (error) {
      toast.error(t('mcp.toast_add_failed', { error: String(error) }))
    } finally {
      setScanSubmitting(false)
    }
  }

  return (
    <div className="flex h-full flex-col">
      <div className="flex items-center justify-between border-b border-border px-6 py-4">
        <h1 className="text-2xl font-semibold text-text-primary">{t('mcp.title')}</h1>
        <div className="flex gap-2">
          <Button variant="outline" size="sm" onClick={() => setImportOpen(true)}><Upload className="mr-1 h-4 w-4" />{t('mcp.import')}</Button>
          <Button variant="outline" size="sm" onClick={async () => {
            if (mcps.length === 0) return
            try {
              const json = await api.exportMcps(mcps.map((m) => m.id))
              const blob = new Blob([json], { type: 'application/json' })
              const url = URL.createObjectURL(blob)
              const anchor = document.createElement('a')
              anchor.href = url
              anchor.download = 'mcps.json'
              anchor.click()
              URL.revokeObjectURL(url)
            } catch (error) {
              toast.error(t('mcp.toast_export_failed', { error: String(error) }))
            }
          }} disabled={mcps.length === 0}><Download className="mr-1 h-4 w-4" />{t('mcp.export')}</Button>
          <Button variant="outline" size="icon" onClick={openScanRoots} disabled={scanRootsLoading} title={scanRootCopy.manage}>
            <Settings2 className="h-4 w-4" />
          </Button>
          <Button variant="outline" size="sm" onClick={handleDetect} disabled={scanSubmitting}>
            <FolderSync className={`mr-1 h-4 w-4 ${scanSubmitting && scanResult === null ? 'animate-spin' : ''}`} />{t('tools.scan')}
          </Button>
          <Button size="sm" onClick={() => { setEditingMcp(null); setDialogOpen(true) }}>
            <Plus className="mr-1 h-4 w-4" />{t('mcp.add_server')}
          </Button>
        </div>
      </div>
      <div className="border-b border-border px-6 py-3">
        <div className="relative max-w-sm">
          <Search className="absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-text-muted" />
          <Input className="pl-9" placeholder={t('mcp.search')} value={search} onChange={(e) => setSearch(e.target.value)} />
        </div>
      </div>
      <div className="flex-1 overflow-auto p-6">
        {error && (
          <div className="mb-4 flex items-center justify-between border border-status-error/30 bg-status-error/10 px-3 py-2 text-sm text-status-error">
            <span>{t('mcp.toast_load_failed', { error })}</span>
            <Button variant="outline" size="sm" onClick={() => void loadMcps()}>{t('common.retry')}</Button>
          </div>
        )}
        {loading ? (
          <div className="space-y-3">{Array.from({ length: 5 }).map((_, i) => <Skeleton key={i} className="h-16 w-full rounded-lg" />)}</div>
        ) : filtered.length === 0 ? (
          <div className="flex h-full flex-col items-center justify-center text-text-muted">
            <p className="mb-4">{t('mcp.empty')}</p>
            <Button onClick={() => { setEditingMcp(null); setDialogOpen(true) }}><Plus className="mr-1 h-4 w-4" />{t('mcp.add_server')}</Button>
          </div>
        ) : (
          <div className="space-y-2">
            {filtered.map((mcp) => {
              const Icon = TYPE_ICONS[mcp.server_type] || Terminal
              const testResult = testResults[mcp.id]
              return (
                <div key={mcp.id} className="flex items-center justify-between rounded-lg border border-border p-4">
                  <div className="flex items-center gap-4">
                    <div className="flex h-10 w-10 items-center justify-center rounded-lg bg-bg-hover">
                      <Icon className="h-5 w-5 text-brand-primary" />
                    </div>
                    <div>
                      <p className="font-medium text-text-primary">{mcp.name}</p>
                      <p className="text-sm text-text-muted">{mcp.description || `${mcp.server_type}://`}</p>
                      {testResult && (
                        <div className={`mt-2 text-xs ${testResult.ok ? 'text-status-success' : 'text-status-error'}`}>
                          <p>{testResult.message}</p>
                          <div className="mt-1 flex flex-wrap items-center gap-1 text-text-muted">
                            <span>{testResult.transport}</span>
                            {testResult.protocolVersion && <span>· MCP {testResult.protocolVersion}</span>}
                            {testResult.serverName && (
                              <span>· {testResult.serverName}{testResult.serverVersion ? ` ${testResult.serverVersion}` : ''}</span>
                            )}
                            <span>· {testResult.latencyMs} ms</span>
                            {testResult.capabilities.map((capability) => (
                              <Badge key={capability} variant="outline" className="text-[10px]">{capability}</Badge>
                            ))}
                          </div>
                        </div>
                      )}
                    </div>
                    <div className="flex gap-1">
                      <Badge variant="outline">{t(`mcp.${mcp.server_type}` as any)}</Badge>
                      {!mcp.trusted && <Badge variant="outline" className="border-status-warning/40 text-status-warning">{i18n.language.toLowerCase().startsWith('zh') ? '未信任' : 'Untrusted'}</Badge>}
                      {mcp.tags?.slice(0, 3).map((tag) => <Badge key={tag} variant="outline" className="text-xs">{tag}</Badge>)}
                    </div>
                  </div>
                  <div className="flex gap-1">
                    <Button variant="ghost" size="icon" title={!mcp.trusted ? (i18n.language.toLowerCase().startsWith('zh') ? '请先编辑并信任此 MCP' : 'Review and trust this MCP first') : t('mcp.test_connection')} onClick={() => handleTest(mcp)} disabled={!mcp.trusted || testingId === mcp.id}>
                      {testingId === mcp.id ? <LoaderCircle className="h-4 w-4 animate-spin" /> : <CircleCheck className="h-4 w-4" />}
                    </Button>
                    <Button variant="ghost" size="icon" onClick={() => { setEditingMcp(mcp); setDialogOpen(true) }}><Pencil className="h-4 w-4" /></Button>
                    <Button variant="ghost" size="icon" onClick={() => setDeleteTarget(mcp)}><Trash2 className="h-4 w-4 text-status-error" /></Button>
                  </div>
                </div>
              )
            })}
          </div>
        )}
      </div>
      <Dialog open={scanRootsOpen} onOpenChange={setScanRootsOpen}>
        <DialogContent className="max-w-2xl">
          <DialogHeader><DialogTitle>{scanRootCopy.title}</DialogTitle></DialogHeader>
          <div className="space-y-3">
            <p className="text-sm text-text-secondary">{scanRootCopy.description}</p>
            {scanRoots.map((root, index) => (
              <div key={`${index}-${root}`} className="flex items-center gap-2">
                <Input value={root} onChange={(event) => updateScanRoot(index, event.target.value)} placeholder={scanRootCopy.placeholder} />
                <Button variant="ghost" size="icon" title={scanRootCopy.remove} onClick={() => setScanRoots((roots) => roots.filter((_, rootIndex) => rootIndex !== index))}>
                  <X className="h-4 w-4 text-status-error" />
                </Button>
              </div>
            ))}
            <Button variant="outline" size="sm" onClick={() => setScanRoots((roots) => [...roots, ''])}>
              <Plus className="mr-1 h-4 w-4" />{scanRootCopy.add}
            </Button>
          </div>
          <DialogFooter>
            <Button variant="outline" onClick={() => setScanRootsOpen(false)} disabled={scanRootsLoading}>{t('common.cancel')}</Button>
            <Button onClick={saveScanRoots} disabled={scanRootsLoading}><Save className="mr-1 h-4 w-4" />{t('common.save')}</Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
      <AddMcpDialog open={dialogOpen} onClose={() => { setDialogOpen(false); setEditingMcp(null) }} onSubmit={editingMcp ? handleEdit : handleAdd} editingMcp={editingMcp} />
      <JsonImportPreviewDialog
        open={importOpen}
        title={t('mcp.import')}
        description={i18n.language.toLowerCase().startsWith('zh') ? '选择 JSON 文件后先检查内容和风险，再选择要导入的 MCP。导入项默认不受信任，整批失败会全部回滚。' : 'Review the file and its risks before importing. Imported MCP servers are untrusted by default and the batch is atomic.'}
        emptyText={i18n.language.toLowerCase().startsWith('zh') ? '文件中没有可导入的 MCP' : 'No importable MCP servers in this file'}
        preview={api.previewMcpImport}
        commit={api.importMcps}
        onImported={(imported) => {
          imported.forEach(addMcp)
          toast.success(t('mcp.import_success', { count: imported.length }))
        }}
        onOpenChange={setImportOpen}
      />
      <Dialog open={!!deleteTarget} onOpenChange={() => setDeleteTarget(null)}>
        <DialogContent>
          <DialogHeader><DialogTitle>{t('mcp.delete_server')}</DialogTitle></DialogHeader>
          <p className="text-sm text-text-secondary">{t('mcp.delete_confirm', { name: deleteTarget?.name })}</p>
          <DialogFooter>
            <Button variant="outline" onClick={() => setDeleteTarget(null)}>{t('common.cancel')}</Button>
            <Button variant="destructive" onClick={handleDelete}>{t('common.delete')}</Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
      <DiscoveryPreviewDialog
        open={scanResult !== null}
        title={discoveryCopy.mcp.title}
        description={discoveryCopy.mcp.description}
        emptyText={discoveryCopy.mcp.empty}
        items={(scanResult?.candidates ?? []).map<DiscoveryPreviewItem>((candidate) => ({
          key: candidate.key,
          name: candidate.name,
          source: candidate.source_path,
          preview: candidate.preview,
          status: candidate.status,
          message: candidate.message,
          tags: [candidate.server_type],
        }))}
        warnings={scanResult?.warnings}
        selectedKeys={selectedScanKeys}
        statusLabels={discoveryCopy.status}
        selectAllLabel={discoveryCopy.selectAll}
        clearLabel={discoveryCopy.clear}
        cancelLabel={discoveryCopy.cancel}
        confirmLabel={discoveryCopy.import}
        warningsLabel={discoveryCopy.warnings}
        busy={scanSubmitting}
        onOpenChange={(open) => {
          if (!open) {
            setScanResult(null)
            setSelectedScanKeys([])
          }
        }}
        onSelectedKeysChange={setSelectedScanKeys}
        onConfirm={() => void handleImportScanned()}
      />
      <ScanProgressDialog
        progress={scanProgress.progress}
        cancelling={scanProgress.cancelling}
        title={i18n.language.toLowerCase().startsWith('zh') ? '正在扫描 MCP 配置' : 'Scanning MCP configurations'}
        scanningLabel={i18n.language.toLowerCase().startsWith('zh') ? '已检查目录' : 'Directories checked'}
        cancellingLabel={i18n.language.toLowerCase().startsWith('zh') ? '正在取消' : 'Cancelling'}
        cancelLabel={i18n.language.toLowerCase().startsWith('zh') ? '取消扫描' : 'Cancel scan'}
        onCancel={() => void scanProgress.cancel()}
      />
    </div>
  )
}
