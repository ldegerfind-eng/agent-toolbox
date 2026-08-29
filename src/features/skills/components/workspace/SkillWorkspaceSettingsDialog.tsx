import { useEffect, useState, type ReactNode } from 'react'
import { FolderOpen, Plus, Save, Trash2 } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { Switch } from '@/components/ui/switch'
import { Textarea } from '@/components/ui/textarea'
import type { AiToolAdapter, SkillWorkspacePreferences, WorkspaceSource, WorkspaceSourceType } from '../../types/workspace'

interface SkillWorkspaceSettingsDialogProps {
  open: boolean
  preferences?: SkillWorkspacePreferences
  busy: boolean
  onOpenChange: (open: boolean) => void
  onBrowseDirectory: () => Promise<string | null>
  onSave: (sources: WorkspaceSource[], adapters: AiToolAdapter[]) => Promise<void>
}

export function SkillWorkspaceSettingsDialog({ open, preferences, busy, onOpenChange, onBrowseDirectory, onSave }: SkillWorkspaceSettingsDialogProps) {
  const [sources, setSources] = useState<WorkspaceSource[]>([])
  const [adapters, setAdapters] = useState<AiToolAdapter[]>([])
  const [sourceError, setSourceError] = useState<string>()
  const [adapterError, setAdapterError] = useState<string>()

  useEffect(() => {
    if (!open) return
    setSources(preferences?.sources ?? [])
    setAdapters(preferences?.adapters ?? [])
    setSourceError(undefined)
    setAdapterError(undefined)
  }, [open, preferences])

  const updateSource = (id: string, patch: Partial<WorkspaceSource>) => {
    setSourceError(undefined)
    setSources((current) => current.map((source) => source.id === id ? { ...source, ...patch } : source))
  }

  const addSource = (sourceType: WorkspaceSourceType) => {
    setSources((current) => [...current, {
      id: createDraftId(sourceType),
      path: '',
      sourceType,
      enabled: true,
    }])
  }

  const chooseSource = async (id: string) => {
    const path = await onBrowseDirectory()
    if (path) updateSource(id, { path })
  }

  const updateAdapter = (index: number, patch: Partial<AiToolAdapter>) => {
    setAdapterError(undefined)
    setAdapters((current) => current.map((adapter, adapterIndex) => adapterIndex === index ? { ...adapter, ...patch } : adapter))
  }

  const addCustomAdapter = () => {
    const suffix = createDraftId('custom-tool').split(':').at(-1) ?? `${Date.now()}`
    setAdapters((current) => [...current, {
      key: `custom-tool-${suffix}`,
      displayName: '自定义 AI 工具',
      projectSkillPatterns: ['.custom-ai/skills'],
      globalSkillPaths: [],
      sharedDirectory: false,
      compatibleToolKeys: [],
      recursiveSkills: true,
      enabled: true,
      custom: true,
      order: 1000,
    }])
  }

  const save = async () => {
    if (sources.some((source) => !source.path.trim())) {
      setSourceError('请先为每个项目来源选择或填写目录，再保存设置。')
      return
    }
    const keys = new Set<string>()
    for (const adapter of adapters) {
      const key = adapter.key.trim().toLowerCase()
      if (!key) {
        setAdapterError('每个 AI 工具都必须填写非空 key。')
        return
      }
      if (keys.has(key)) {
        setAdapterError(`AI 工具 key 不能重复：${key}`)
        return
      }
      keys.add(key)
      const invalidPattern = adapter.projectSkillPatterns.find((pattern) => !isValidProjectPattern(pattern))
      if (invalidPattern) {
        setAdapterError(`项目级 Skill 路径必须是安全的相对路径：${invalidPattern}`)
        return
      }
      const invalidGlobalPath = adapter.globalSkillPaths.find((path) => !isAbsoluteOrHomePath(path))
      if (invalidGlobalPath) {
        setAdapterError(`全局 Skill 路径必须是绝对路径或以 ~ 开头：${invalidGlobalPath}`)
        return
      }
    }
    await onSave(sources, adapters)
  }

  return (
    <Dialog open={open} onOpenChange={(nextOpen) => !busy && onOpenChange(nextOpen)}>
      <DialogContent className="flex max-h-[90vh] max-w-5xl flex-col overflow-hidden p-0">
        <DialogHeader className="border-b border-border px-6 py-5">
          <DialogTitle>项目与 AI 工具设置</DialogTitle>
          <DialogDescription>项目集合目录只识别一级子目录；手动项目把所选目录本身作为项目。工具目录只决定分类，不会改变项目边界。</DialogDescription>
        </DialogHeader>
        <div className="min-h-0 flex-1 space-y-6 overflow-y-auto px-6 py-5">
          <section className="space-y-3">
            <div className="flex items-center justify-between gap-3"><div><h3 className="font-semibold text-text-primary">项目来源</h3><p className="text-sm text-text-muted">扫描结果不会持久化，刷新后由当前文件系统整体替换。</p></div><div className="flex gap-2"><Button size="sm" variant="outline" onClick={() => addSource('scan-root')}><Plus className="mr-1 h-4 w-4" />项目集合目录</Button><Button size="sm" variant="outline" onClick={() => addSource('manual-project')}><Plus className="mr-1 h-4 w-4" />手动项目</Button></div></div>
            {sources.length === 0 ? <p className="rounded-md border border-dashed border-border p-3 text-sm text-text-muted">尚未配置项目来源。</p> : sources.map((source) => (
              <div key={source.id} className="grid gap-2 rounded-md border border-border p-3 md:grid-cols-[10rem_minmax(0,1fr)_auto_auto] md:items-center">
                <select aria-label={`来源类型 ${source.id}`} value={source.sourceType} className="h-9 rounded-md border border-border bg-bg-base px-2 text-sm" onChange={(event) => updateSource(source.id, { sourceType: event.target.value as WorkspaceSourceType })}><option value="scan-root">项目集合目录</option><option value="manual-project">手动项目</option></select>
                <Input aria-label={`来源路径 ${source.id}`} value={source.path} placeholder="D:\\workspaces" onChange={(event) => updateSource(source.id, { path: event.target.value })} />
                <Button type="button" size="icon" variant="outline" aria-label={`选择目录 ${source.id}`} onClick={() => void chooseSource(source.id)}><FolderOpen className="h-4 w-4" /></Button>
                <div className="flex items-center gap-2"><Switch checked={source.enabled} aria-label={`启用来源 ${source.id}`} onCheckedChange={(enabled) => updateSource(source.id, { enabled })} /><Button type="button" size="icon" variant="ghost" aria-label={`删除来源 ${source.id}`} onClick={() => setSources((current) => current.filter((item) => item.id !== source.id))}><Trash2 className="h-4 w-4 text-status-error" /></Button></div>
              </div>
            ))}
            {sourceError && <p role="alert" className="text-sm text-status-error">{sourceError}</p>}
          </section>

          <section className="space-y-3 border-t border-border pt-6">
            <div className="flex items-center justify-between gap-3"><div><h3 className="font-semibold text-text-primary">AI 工具适配器</h3><p className="text-sm text-text-muted">路径按完整目录片段匹配；未证实的工具作为禁用模板，需要用户填写路径后才会扫描。</p></div><Button size="sm" variant="outline" onClick={addCustomAdapter}><Plus className="mr-1 h-4 w-4" />自定义工具</Button></div>
            <div className="space-y-3">
              {adapters.map((adapter, index) => <AdapterEditor key={adapter.custom ? `custom-${index}` : adapter.key} adapter={adapter} onChange={(patch) => updateAdapter(index, patch)} onRemove={adapter.custom ? () => setAdapters((current) => current.filter((_, adapterIndex) => adapterIndex !== index)) : undefined} />)}
            </div>
            {adapterError && <p role="alert" className="text-sm text-status-error">{adapterError}</p>}
          </section>
        </div>
        <DialogFooter className="border-t border-border px-6 py-4"><Button variant="outline" disabled={busy} onClick={() => onOpenChange(false)}>取消</Button><Button disabled={busy} onClick={() => void save()}><Save className="mr-1 h-4 w-4" />{busy ? '正在保存…' : '保存设置'}</Button></DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

function AdapterEditor({ adapter, onChange, onRemove }: { adapter: AiToolAdapter; onChange: (patch: Partial<AiToolAdapter>) => void; onRemove?: () => void }) {
  return (
    <details className="rounded-md border border-border p-3" open={adapter.custom}>
      <summary className="flex cursor-pointer list-none items-center gap-3"><span className="min-w-0 flex-1 truncate font-medium text-text-primary">{adapter.displayName}</span><span className="font-mono text-xs text-text-muted">{adapter.key}</span><span className="flex items-center gap-2 text-xs text-text-secondary" onClick={(event) => event.preventDefault()}><Switch checked={adapter.enabled} aria-label={`启用工具 ${adapter.displayName}`} onCheckedChange={(enabled) => onChange({ enabled })} />启用</span></summary>
      <div className="mt-4 grid gap-3 border-t border-border pt-4 md:grid-cols-2">
        <Field label="工具名称"><Input value={adapter.displayName} disabled={!adapter.custom} onChange={(event) => onChange({ displayName: event.target.value })} /></Field>
        <Field label="工具 key"><Input value={adapter.key} disabled={!adapter.custom} onChange={(event) => onChange({ key: event.target.value.trim().toLowerCase() })} /></Field>
        <Field label="项目级 Skill 相对路径"><Textarea value={adapter.projectSkillPatterns.join('\n')} onChange={(event) => onChange({ projectSkillPatterns: splitLines(event.target.value) })} /></Field>
        <Field label="全局 Skill 路径"><Textarea value={adapter.globalSkillPaths.join('\n')} onChange={(event) => onChange({ globalSkillPaths: splitLines(event.target.value) })} /></Field>
        <Field label="兼容工具标签"><Input value={adapter.compatibleToolKeys.join(', ')} onChange={(event) => onChange({ compatibleToolKeys: event.target.value.split(',').map((value) => value.trim()).filter(Boolean) })} /></Field>
        <Field label="分类排序"><Input type="number" value={adapter.order} onChange={(event) => onChange({ order: Number(event.target.value) || 0 })} /></Field>
        <label className="flex items-center gap-2 text-sm text-text-secondary"><Switch checked={adapter.recursiveSkills} onCheckedChange={(recursiveSkills) => onChange({ recursiveSkills })} />递归扫描 Skill</label>
        <label className="flex items-center gap-2 text-sm text-text-secondary"><Switch checked={adapter.sharedDirectory} onCheckedChange={(sharedDirectory) => onChange({ sharedDirectory })} />共享物理目录</label>
      </div>
      {onRemove && <div className="mt-3 flex justify-end"><Button variant="ghost" size="sm" onClick={onRemove}><Trash2 className="mr-1 h-4 w-4 text-status-error" />删除自定义工具</Button></div>}
    </details>
  )
}

function Field({ label, children }: { label: string; children: ReactNode }) {
  return <label className="space-y-1 text-sm text-text-secondary"><span>{label}</span>{children}</label>
}

function splitLines(value: string) {
  return value.split(/\r?\n/).map((item) => item.trim()).filter(Boolean)
}

function isValidProjectPattern(value: string) {
  const normalized = value.trim().replaceAll('\\', '/')
  return Boolean(normalized)
    && !normalized.startsWith('/')
    && !/^[a-zA-Z]:/.test(normalized)
    && normalized.split('/').every((part) => Boolean(part) && part !== '.' && part !== '..')
}

function isAbsoluteOrHomePath(value: string) {
  const path = value.trim()
  return /^(?:[a-zA-Z]:[\\/]|\\\\|~(?:[\\/]|$))/.test(path)
}

function createDraftId(prefix: string) {
  const randomId = globalThis.crypto?.randomUUID?.()
    ?? `${Date.now()}-${Math.random().toString(36).slice(2)}`
  return `${prefix}:${randomId}`
}
