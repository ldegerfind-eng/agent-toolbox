import { useEffect, useState, type ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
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
  const { t } = useTranslation()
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
      displayName: t('skills.workspace.settings.adapters.custom_default_name'),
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
      setSourceError(t('skills.workspace.settings.errors.source_required'))
      return
    }
    const keys = new Set<string>()
    for (const adapter of adapters) {
      const key = adapter.key.trim().toLowerCase()
      if (!key) {
        setAdapterError(t('skills.workspace.settings.errors.adapter_key_required'))
        return
      }
      if (keys.has(key)) {
        setAdapterError(t('skills.workspace.settings.errors.adapter_key_duplicate', { key }))
        return
      }
      keys.add(key)
      const invalidPattern = adapter.projectSkillPatterns.find((pattern) => !isValidProjectPattern(pattern))
      if (invalidPattern) {
        setAdapterError(t('skills.workspace.settings.errors.adapter_pattern_invalid', { pattern: invalidPattern }))
        return
      }
      const invalidGlobalPath = adapter.globalSkillPaths.find((path) => !isAbsoluteOrHomePath(path))
      if (invalidGlobalPath) {
        setAdapterError(t('skills.workspace.settings.errors.adapter_global_path_invalid', { path: invalidGlobalPath }))
        return
      }
    }
    await onSave(sources, adapters)
  }

  return (
    <Dialog open={open} onOpenChange={(nextOpen) => !busy && onOpenChange(nextOpen)}>
      <DialogContent className="flex max-h-[90vh] max-w-5xl flex-col overflow-hidden p-0">
        <DialogHeader className="border-b border-border px-6 py-5">
          <DialogTitle>{t('skills.workspace.settings.title')}</DialogTitle>
          <DialogDescription>{t('skills.workspace.settings.description')}</DialogDescription>
        </DialogHeader>
        <div className="min-h-0 flex-1 space-y-6 overflow-y-auto px-6 py-5">
          <section className="space-y-3">
            <div className="flex items-center justify-between gap-3"><div><h3 className="font-semibold text-text-primary">{t('skills.workspace.settings.sources.title')}</h3><p className="text-sm text-text-muted">{t('skills.workspace.settings.sources.description')}</p></div><div className="flex gap-2"><Button size="sm" variant="outline" onClick={() => addSource('scan-root')}><Plus className="mr-1 h-4 w-4" />{t('skills.workspace.settings.sources.scan_root')}</Button><Button size="sm" variant="outline" onClick={() => addSource('manual-project')}><Plus className="mr-1 h-4 w-4" />{t('skills.workspace.settings.sources.manual_project')}</Button></div></div>
            {sources.length === 0 ? <p className="rounded-md border border-dashed border-border p-3 text-sm text-text-muted">{t('skills.workspace.settings.sources.empty')}</p> : sources.map((source) => (
              <div key={source.id} className="grid gap-2 rounded-md border border-border p-3 md:grid-cols-[10rem_minmax(0,1fr)_auto_auto] md:items-center">
                <select aria-label={t('skills.workspace.settings.sources.type_label', { id: source.id })} value={source.sourceType} className="h-9 rounded-md border border-border bg-bg-base px-2 text-sm" onChange={(event) => updateSource(source.id, { sourceType: event.target.value as WorkspaceSourceType })}><option value="scan-root">{t('skills.workspace.settings.sources.scan_root')}</option><option value="manual-project">{t('skills.workspace.settings.sources.manual_project')}</option></select>
                <Input aria-label={t('skills.workspace.settings.sources.path_label', { id: source.id })} value={source.path} placeholder="D:\\workspaces" onChange={(event) => updateSource(source.id, { path: event.target.value })} />
                <Button type="button" size="icon" variant="outline" aria-label={t('skills.workspace.settings.sources.choose_directory', { id: source.id })} onClick={() => void chooseSource(source.id)}><FolderOpen className="h-4 w-4" /></Button>
                <div className="flex items-center gap-2"><Switch checked={source.enabled} aria-label={t('skills.workspace.settings.sources.enable_label', { id: source.id })} onCheckedChange={(enabled) => updateSource(source.id, { enabled })} /><Button type="button" size="icon" variant="ghost" aria-label={t('skills.workspace.settings.sources.delete_label', { id: source.id })} onClick={() => setSources((current) => current.filter((item) => item.id !== source.id))}><Trash2 className="h-4 w-4 text-status-error" /></Button></div>
              </div>
            ))}
            {sourceError && <p role="alert" className="text-sm text-status-error">{sourceError}</p>}
          </section>

          <section className="space-y-3 border-t border-border pt-6">
            <div className="flex items-center justify-between gap-3"><div><h3 className="font-semibold text-text-primary">{t('skills.workspace.settings.adapters.title')}</h3><p className="text-sm text-text-muted">{t('skills.workspace.settings.adapters.description')}</p></div><Button size="sm" variant="outline" onClick={addCustomAdapter}><Plus className="mr-1 h-4 w-4" />{t('skills.workspace.settings.adapters.add_custom')}</Button></div>
            <div className="space-y-3">
              {adapters.map((adapter, index) => <AdapterEditor key={adapter.custom ? `custom-${index}` : adapter.key} adapter={adapter} onChange={(patch) => updateAdapter(index, patch)} onRemove={adapter.custom ? () => setAdapters((current) => current.filter((_, adapterIndex) => adapterIndex !== index)) : undefined} />)}
            </div>
            {adapterError && <p role="alert" className="text-sm text-status-error">{adapterError}</p>}
          </section>
        </div>
        <DialogFooter className="border-t border-border px-6 py-4"><Button variant="outline" disabled={busy} onClick={() => onOpenChange(false)}>{t('skills.workspace.settings.cancel')}</Button><Button disabled={busy} onClick={() => void save()}><Save className="mr-1 h-4 w-4" />{busy ? t('skills.workspace.settings.saving') : t('skills.workspace.settings.save')}</Button></DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

function AdapterEditor({ adapter, onChange, onRemove }: { adapter: AiToolAdapter; onChange: (patch: Partial<AiToolAdapter>) => void; onRemove?: () => void }) {
  const { t } = useTranslation()
  return (
    <details className="rounded-md border border-border p-3" open={adapter.custom}>
      <summary className="flex cursor-pointer list-none items-center gap-3"><span className="min-w-0 flex-1 truncate font-medium text-text-primary">{adapter.displayName}</span><span className="font-mono text-xs text-text-muted">{adapter.key}</span><span className="flex items-center gap-2 text-xs text-text-secondary" onClick={(event) => event.preventDefault()}><Switch checked={adapter.enabled} aria-label={t('skills.workspace.settings.adapters.enable_label', { name: adapter.displayName })} onCheckedChange={(enabled) => onChange({ enabled })} />{t('skills.workspace.settings.adapters.enabled')}</span></summary>
      <div className="mt-4 grid gap-3 border-t border-border pt-4 md:grid-cols-2">
        <Field label={t('skills.workspace.settings.adapters.display_name')}><Input value={adapter.displayName} disabled={!adapter.custom} onChange={(event) => onChange({ displayName: event.target.value })} /></Field>
        <Field label={t('skills.workspace.settings.adapters.key')}><Input value={adapter.key} disabled={!adapter.custom} onChange={(event) => onChange({ key: event.target.value.trim().toLowerCase() })} /></Field>
        <Field label={t('skills.workspace.settings.adapters.project_patterns')}><Textarea value={adapter.projectSkillPatterns.join('\n')} onChange={(event) => onChange({ projectSkillPatterns: splitLines(event.target.value) })} /></Field>
        <Field label={t('skills.workspace.settings.adapters.global_paths')}><Textarea value={adapter.globalSkillPaths.join('\n')} onChange={(event) => onChange({ globalSkillPaths: splitLines(event.target.value) })} /></Field>
        <Field label={t('skills.workspace.settings.adapters.compatible_tools')}><Input value={adapter.compatibleToolKeys.join(', ')} onChange={(event) => onChange({ compatibleToolKeys: event.target.value.split(',').map((value) => value.trim()).filter(Boolean) })} /></Field>
        <Field label={t('skills.workspace.settings.adapters.order')}><Input type="number" value={adapter.order} onChange={(event) => onChange({ order: Number(event.target.value) || 0 })} /></Field>
        <label className="flex items-center gap-2 text-sm text-text-secondary"><Switch checked={adapter.recursiveSkills} onCheckedChange={(recursiveSkills) => onChange({ recursiveSkills })} />{t('skills.workspace.settings.adapters.recursive')}</label>
        <label className="flex items-center gap-2 text-sm text-text-secondary"><Switch checked={adapter.sharedDirectory} onCheckedChange={(sharedDirectory) => onChange({ sharedDirectory })} />{t('skills.workspace.settings.adapters.shared_directory')}</label>
      </div>
      {onRemove && <div className="mt-3 flex justify-end"><Button variant="ghost" size="sm" onClick={onRemove}><Trash2 className="mr-1 h-4 w-4 text-status-error" />{t('skills.workspace.settings.adapters.remove_custom')}</Button></div>}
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
