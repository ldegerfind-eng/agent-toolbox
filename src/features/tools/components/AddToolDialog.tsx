import { useState, useEffect, useCallback } from 'react'
import { useForm } from 'react-hook-form'
import { zodResolver } from '@hookform/resolvers/zod'
import { z } from 'zod'
import { useTranslation } from 'react-i18next'
import {
  Dialog,
  DialogContent,
  DialogHeader,
  DialogTitle,
  DialogFooter,
} from '@/components/ui/dialog'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Textarea } from '@/components/ui/textarea'
import { Label } from '@/components/ui/label'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
import { Badge } from '@/components/ui/badge'
import { Plus, X, Trash2, FolderOpen, FolderSearch, ChevronDown, ChevronRight, CheckCircle2, XCircle } from 'lucide-react'
import { open as openDialog } from '@tauri-apps/plugin-dialog'
import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow'
import { toast } from 'sonner'

import type { CreateToolPayload, InstallMethod, Tool, ToolGroup } from '../types'
import { getToolMetadata } from '../constants/toolMetadata'
import { getFaviconUrl } from '@/lib/utils'
import { listExecutables, checkPathExists, findIconsInDir, readFileAsDataUrl, extractExeIconAsDataUrl } from '../services/toolsApi'

const schema = z.object({
  name: z.string().min(1, 'Name is required'),
  description: z.string().optional(),
  category: z.string(),
  homepage: z.string().optional(),
  executable: z.string().optional(),
  executable_path: z.string().optional(),
  launch_args: z.string().optional(),
  working_dir: z.string().optional(),
  icon_value: z.string().optional(),
  group_id: z.string().optional(),
})

type FormData = z.infer<typeof schema>

interface AddToolDialogProps {
  open: boolean
  onClose: () => void
  onSubmit: (payload: CreateToolPayload) => Promise<void>
  editingTool?: Tool | null
  groups?: ToolGroup[]
}

interface MethodDraft {
  id: string
  platform: string
  type: string
  package: string
  url: string
  installerType: string
  installArgs: string
  destination: string
  sha256: string
}

const DEFAULT_METHODS: MethodDraft[] = [
  { id: 'm1', platform: 'win32', type: 'manual', package: '', url: '', installerType: 'exe', installArgs: '', destination: '', sha256: '' },
]

const CATEGORY_TAGS: Record<string, string[]> = {
  editor: ['editor', 'AI', 'coding'],
  terminal: ['terminal', 'CLI', 'developer'],
  assistant: ['AI', 'assistant', 'agent'],
  manager: ['manager', 'productivity', 'tool'],
  other: ['tool'],
}

const COMMON_TAGS = ['AI', 'editor', 'terminal', 'CLI', 'assistant', 'agent', 'coding', 'developer', 'manager', 'productivity', 'local']

function inferHomepageFromName(name: string) {
  const normalized = name
    .trim()
    .toLowerCase()
    .replace(/\.(exe|cmd|bat|app)$/i, '')
    .replace(/[-_]+/g, ' ')
    .replace(/\s+/g, ' ')
  const compact = normalized.replace(/\s+/g, '')
  if (!compact) return undefined
  return `https://${compact}.com`
}

function getFormDefaults(editingTool?: Tool | null): FormData {
  return {
    name: editingTool?.name || '',
    description: editingTool?.description || '',
    category: editingTool?.category || 'other',
    homepage: editingTool?.homepage || '',
    executable: editingTool?.executable || '',
    executable_path: editingTool?.executable_path || '',
    launch_args: editingTool?.launch_args?.join(' ') || '',
    working_dir: editingTool?.working_dir || '',
    icon_value: editingTool?.icon_value || '',
    group_id: editingTool?.group_id || 'none',
  }
}

function getMethodDrafts(editingTool?: Tool | null): MethodDraft[] {
  return editingTool?.install_methods?.map((m) => ({
    id: m.id,
    platform: m.platform,
    type: m.type,
    package: (m.config as Record<string, string>)?.package || '',
    url: (m.config as Record<string, string>)?.url || '',
    installerType: (m.config as Record<string, string>)?.installer_type || 'exe',
    installArgs: ((m.config as Record<string, unknown>)?.install_args as string[])?.join(' ') || '',
    destination: (m.config as Record<string, string>)?.dest || '',
    sha256: (m.config as Record<string, string>)?.sha256 || '',
  })) || DEFAULT_METHODS
}

export default function AddToolDialog({
  open,
  onClose,
  onSubmit,
  editingTool,
  groups = [],
}: AddToolDialogProps) {
  const { t } = useTranslation()
  const [tags, setTags] = useState<string[]>(editingTool?.tags || [])
  const [tagInput, setTagInput] = useState('')
  const [detectPaths, setDetectPaths] = useState<string[]>(editingTool?.detect_paths || [])
  const [pathInput, setPathInput] = useState('')
  const [showAdvanced, setShowAdvanced] = useState(!!editingTool)

  const [methods, setMethods] = useState<MethodDraft[]>(() => getMethodDrafts(editingTool))
  const [submitting, setSubmitting] = useState(false)

  const form = useForm<FormData>({
    resolver: zodResolver(schema),
    defaultValues: getFormDefaults(editingTool),
  })

  useEffect(() => {
    if (!open) return
    form.reset(getFormDefaults(editingTool))
    setTags(editingTool?.tags || [])
    setTagInput('')
    setDetectPaths(editingTool?.detect_paths || [])
    setPathInput('')
    setPathStatuses({})
    setShowAdvanced(!!editingTool)
    setMethods(getMethodDrafts(editingTool))
  }, [open, editingTool, form])

  const handleSubmit = async (data: FormData) => {
    setSubmitting(true)
    try {
      const optionalText = (value?: string) => {
        const trimmed = value?.trim()
        return trimmed || undefined
      }
      for (const method of methods.filter((item) => item.type === 'download' || item.type === 'extract')) {
        if (!method.url.trim().startsWith('https://')) {
          throw new Error('Download and archive URLs must use HTTPS')
        }
        if (!/^[a-fA-F0-9]{64}$/.test(method.sha256.trim())) {
          throw new Error('Download and archive methods require a valid SHA-256 checksum')
        }
        if (method.type === 'extract' && !method.destination.trim()) {
          throw new Error('Archive extraction requires a destination directory')
        }
      }
      const installMethods = methods.map((m) => ({
        id: m.id,
        platform: m.platform,
        type: m.type,
        config: m.type === 'winget' || m.type === 'brew'
          ? { package: m.package.trim() }
          : m.type === 'download'
            ? { url: m.url.trim(), installer_type: m.installerType, install_args: m.installArgs.split(' ').filter(Boolean), sha256: m.sha256.trim() }
            : m.type === 'extract'
              ? { url: m.url.trim(), dest: m.destination.trim(), sha256: m.sha256.trim() }
              : {},
      })) as InstallMethod[]

      await onSubmit({
        name: data.name.trim(),
        description: optionalText(data.description),
        category: data.category,
        homepage: optionalText(data.homepage),
        executable: optionalText(data.executable),
        executable_path: optionalText(data.executable_path),
        working_dir: optionalText(data.working_dir),
        icon_value: optionalText(data.icon_value),
        tags,
        detect_paths: detectPaths.map((path) => path.trim()).filter(Boolean),
        install_methods: installMethods,
        group_id: data.group_id === 'none' ? '' : data.group_id,
        launch_args: data.launch_args
          ? data.launch_args.split(' ').filter(Boolean)
          : undefined,
      })
      onClose()
    } catch (e) {
      toast.error(`添加失败: ${String(e)}`)
    } finally {
      setSubmitting(false)
    }
  }

  const addTags = useCallback((values: string[]) => {
    const clean = values.map((tag) => tag.trim()).filter(Boolean)
    if (clean.length === 0) return
    setTags((current) => {
      const seen = new Set(current.map((tag) => tag.toLowerCase()))
      const next = clean.filter((tag) => !seen.has(tag.toLowerCase()))
      return next.length > 0 ? [...current, ...next] : current
    })
  }, [])

  const addTag = () => {
    addTags([tagInput])
    setTagInput('')
  }

  const handleCategoryChange = (category: string) => {
    form.setValue('category', category)
    const nextAutoTags = CATEGORY_TAGS[category] ?? []
    const nextAutoSet = new Set(nextAutoTags.map((tag) => tag.toLowerCase()))
    const allCategoryTags = new Set(
      Object.values(CATEGORY_TAGS).flat().map((tag) => tag.toLowerCase()),
    )
    setTags((current) => {
      const kept = current.filter((tag) => {
        const key = tag.toLowerCase()
        return !allCategoryTags.has(key) || nextAutoSet.has(key)
      })
      const seen = new Set(kept.map((tag) => tag.toLowerCase()))
      const next = nextAutoTags.filter((tag) => !seen.has(tag.toLowerCase()))
      return [...kept, ...next]
    })
  }

  const addPath = () => {
    const val = pathInput.trim()
    if (val) {
      setDetectPaths((current) => current.includes(val) ? current : [...current, val])
      checkPathStatus(val)
    }
    setPathInput('')
  }

  const [pathStatuses, setPathStatuses] = useState<Record<string, boolean | null>>({})

  const checkPathStatus = useCallback(async (p: string) => {
    if (!p) return
    try {
      const exists = await checkPathExists(p)
      setPathStatuses((s) => ({ ...s, [p]: exists }))
    } catch {
      setPathStatuses((s) => ({ ...s, [p]: null }))
    }
  }, [])

  useEffect(() => {
    detectPaths.forEach((p) => { if (!(p in pathStatuses)) checkPathStatus(p) })
  }, [detectPaths, checkPathStatus, pathStatuses])

  const browseFile = async () => {
    try {
      const selected = await openDialog({ multiple: false })
      if (selected && typeof selected === 'string') {
        setPathInput(selected)
        await autoFillFromPath(selected)
      }
    } catch {
      const input = document.createElement('input')
      input.type = 'file'
      input.onchange = () => {
        const file = input.files?.[0]
        if (file) {
          setPathInput((file as any).path ?? file.name)
        }
      }
      input.click()
    }
  }

  const [dragging, setDragging] = useState(false)

  const autoFillFromFolder = useCallback(async (folderPath: string) => {
    const sep = folderPath.includes('\\') ? '\\' : '/'
    const folderName = folderPath.split(sep).pop() || 'tool'

    form.setValue('name', folderName)

    setDetectPaths((current) => current.includes(folderPath) ? current : [...current, folderPath])
    checkPathStatus(folderPath)

    const metadata = getToolMetadata(folderName)
    if (metadata) {
      form.setValue('category', metadata.category)
      form.setValue('homepage', metadata.homepage || '')
      form.setValue('description', metadata.description || '')
      form.setValue('icon_value', metadata.icon_value || '')
      if (metadata.tags.length > 0) {
        setTags((current) => {
          const newTags = metadata.tags.filter((tag) => !current.includes(tag))
          return newTags.length > 0 ? [...current, ...newTags] : current
        })
      }
    } else if (!form.getValues('homepage')) {
      const inferredHomepage = inferHomepageFromName(folderName)
      if (inferredHomepage) {
        form.setValue('homepage', inferredHomepage)
      }
    }

    try {
      const exes = await listExecutables(folderPath)
      if (exes.length > 0) {
        form.setValue('executable', exes[0])
        form.setValue('working_dir', folderPath)
        if (!form.getValues('icon_value')) {
          const exePath = `${folderPath}${sep}${exes[0]}`
          try {
            form.setValue('icon_value', await extractExeIconAsDataUrl(exePath))
          } catch {
            // fall back to local image/favicon lookup below
          }
        }
        toast.success(`已识别 "${folderName}"，找到 ${exes.length} 个可执行文件`)
      } else {
        form.setValue('executable', `${folderName}.exe`)
        form.setValue('working_dir', folderPath)
        toast.success(`已识别 "${folderName}"，自动填入了名称和分类`)
      }
    } catch {
      form.setValue('executable', `${folderName}.exe`)
      form.setValue('working_dir', folderPath)
      toast.success(`已识别 "${folderName}"，自动填入了名称和分类`)
    }

    // Search for logo/icon files in the folder
    if (!metadata?.icon_value) {
      try {
        const icons = await findIconsInDir(folderPath)
        if (icons.length > 0) {
          try {
            form.setValue('icon_value', await readFileAsDataUrl(icons[0]))
          } catch {
            form.setValue('icon_value', icons[0])
          }
        }
      } catch {
        // ignore icon scan errors
      }
    }

    // Fallback: if no icon yet but we have a homepage, use favicon URL
    if (!form.getValues('icon_value')) {
      const hp = form.getValues('homepage')
      if (hp) {
        const fav = getFaviconUrl(hp)
        if (fav) form.setValue('icon_value', fav)
      }
    }
  }, [checkPathStatus, form])

  useEffect(() => {
    if (!open) return
    let unlisten: Promise<() => void> | null = null
    try {
      unlisten = getCurrentWebviewWindow().onDragDropEvent(async (event) => {
        if (event.payload.type === 'over') {
          setDragging(true)
        } else if (event.payload.type === 'drop') {
          setDragging(false)
          const paths = event.payload.paths
          if (paths.length > 0) {
            await autoFillFromFolder(paths[0])
          }
        } else {
          setDragging(false)
        }
      })
    } catch {
      // Tauri API not available (e.g. in tests)
    }
    return () => { unlisten?.then((fn) => fn()).catch(() => {}) }
  }, [open, autoFillFromFolder])

  const browseFolder = async () => {
    try {
      const selected = await openDialog({ directory: true, multiple: false })
      if (selected && typeof selected === 'string') {
        await autoFillFromFolder(selected)
      }
    } catch {
      toast('文件夹选择需要在桌面应用中操作')
    }
  }

  const autoFillFromPath = async (filePath: string) => {
    const sep = filePath.includes('\\') ? '\\' : '/'
    const parts = filePath.split(sep)
    const fileName = parts[parts.length - 1] || ''
    const extIndex = fileName.lastIndexOf('.')
    const baseName = extIndex > 0 ? fileName.substring(0, extIndex) : fileName
    const workingDir = parts.slice(0, -1).join(sep)

    if (!form.getValues('name')) {
      form.setValue('name', baseName)
    }
    if (!form.getValues('executable')) {
      form.setValue('executable', fileName)
    }
    form.setValue('executable_path', filePath)
    if (!form.getValues('icon_value') && fileName.toLowerCase().endsWith('.exe')) {
      try {
        form.setValue('icon_value', await extractExeIconAsDataUrl(filePath))
      } catch {
        // fall back to metadata/local image/favicon lookup below
      }
    }
    if (workingDir) {
      form.setValue('working_dir', workingDir)
    }
    if (filePath && !detectPaths.includes(filePath)) {
      setDetectPaths((current) => current.includes(filePath) ? current : [...current, filePath])
      checkPathStatus(filePath)
    }

    // Look up metadata for auto-fill
    const metadata = getToolMetadata(baseName)
    if (metadata) {
      if (!form.getValues('category') || form.getValues('category') === 'other') {
        form.setValue('category', metadata.category)
      }
      if (!form.getValues('homepage')) {
        form.setValue('homepage', metadata.homepage || '')
      }
      if (!form.getValues('description')) {
        form.setValue('description', metadata.description || '')
      }
      if (metadata.icon_value && !form.getValues('icon_value')) {
        form.setValue('icon_value', metadata.icon_value)
      }
      if (metadata.tags.length > 0) {
        setTags((current) => {
          const newTags = metadata.tags.filter((tag) => !current.includes(tag))
          return newTags.length > 0 ? [...current, ...newTags] : current
        })
      }
    } else if (!form.getValues('homepage')) {
      const inferredHomepage = inferHomepageFromName(baseName)
      if (inferredHomepage) {
        form.setValue('homepage', inferredHomepage)
      }
    }

    // Search for logo/icon files in the same directory
    if (!form.getValues('icon_value') && workingDir) {
      try {
        const icons = await findIconsInDir(workingDir)
        if (icons.length > 0) {
          try {
            form.setValue('icon_value', await readFileAsDataUrl(icons[0]))
          } catch {
            form.setValue('icon_value', icons[0])
          }
        }
      } catch {
        // ignore icon scan errors
      }
    }

    // Fallback: if no icon yet but we have a homepage, use favicon URL
    if (!form.getValues('icon_value')) {
      const hp = form.getValues('homepage')
      if (hp) {
        const fav = getFaviconUrl(hp)
        if (fav) form.setValue('icon_value', fav)
      }
    }
  }

  // When user fills in homepage, auto-generate favicon if icon is empty
  const watchedHomepage = form.watch('homepage')
  const watchedIconValue = form.watch('icon_value')
  useEffect(() => {
    if (watchedIconValue) return
    const fav = getFaviconUrl(watchedHomepage)
    if (fav) form.setValue('icon_value', fav)
  }, [watchedHomepage, watchedIconValue, form])

  const addMethod = () => {
    const newId = `m${methods.length + 1}`
    setMethods([...methods, { id: newId, platform: 'win32', type: 'manual', package: '', url: '', installerType: 'exe', installArgs: '', destination: '', sha256: '' }])
  }

  const updateMethod = (index: number, field: keyof MethodDraft, value: string) => {
    const updated = [...methods]
    updated[index] = { ...updated[index], [field]: value }
    if (field === 'type' && value === 'manual') {
      updated[index].package = ''
      updated[index].url = ''
    }
    setMethods(updated)
  }

  const removeMethod = (index: number) => {
    setMethods(methods.filter((_, i) => i !== index))
  }

  return (
    <Dialog open={open} onOpenChange={onClose} key={editingTool?.id || 'new' + String(open)}>
      <DialogContent className="max-h-[88vh] max-w-3xl overflow-auto p-0">
        <DialogHeader>
          <DialogTitle className="px-6 pt-6">
            {editingTool ? t('tools.edit') : t('tools.add_tool')}
          </DialogTitle>
        </DialogHeader>

        <form onSubmit={form.handleSubmit(handleSubmit)} className="space-y-6 px-6 pb-6">
          {!editingTool && (
            <button
              type="button"
              onClick={browseFolder}
              className={`flex w-full flex-col items-center justify-center gap-3 rounded-lg border-2 border-dashed py-8 transition-colors ${
                dragging
                  ? 'border-brand-primary bg-brand-primary/20 scale-[1.02]'
                  : 'border-brand-primary/40 bg-brand-primary/5 hover:border-brand-primary hover:bg-brand-primary/10'
              }`}
            >
              <FolderSearch className={`h-10 w-10 ${dragging ? 'text-brand-hover' : 'text-brand-primary'}`} />
              <div>
                <p className={`font-medium ${dragging ? 'text-brand-hover' : 'text-brand-primary'}`}>选择文件夹自动识别</p>
                <p className="mt-1 text-sm text-text-muted">
                  {dragging ? '松开以添加工具' : '选择工具安装目录，或拖入文件夹'}
                </p>
              </div>
            </button>
          )}

          <section className="rounded-lg border border-border bg-bg-card p-4">
            <div className="grid gap-4 md:grid-cols-2">
              <div>
                <Label htmlFor="tool-name">{t('tools.name')} *</Label>
                <Input id="tool-name" {...form.register('name')} placeholder="Cursor" />
                {form.formState.errors.name && (
                  <p className="mt-1 text-xs text-status-error">{form.formState.errors.name.message}</p>
                )}
              </div>
              <div>
                <Label htmlFor="tool-executable">{t('tools.executable')}</Label>
                <Input id="tool-executable" {...form.register('executable')} placeholder="Cursor.exe" />
              </div>
              <div className="md:col-span-2">
                <div className="flex items-center justify-between">
                  <Label className="text-sm">{t('tools.detect_path')}</Label>
                  <div className="flex gap-1">
                    <Button type="button" variant="ghost" size="sm" onClick={browseFolder} title="选择文件夹"><FolderSearch className="h-3 w-3" /></Button>
                    <Button type="button" variant="ghost" size="sm" onClick={browseFile} title="选择文件"><FolderOpen className="h-3 w-3" /></Button>
                    <Button type="button" variant="ghost" size="sm" onClick={addPath} disabled={!pathInput.trim()}><Plus className="h-3 w-3" /></Button>
                  </div>
                </div>
                <div className="mt-1 space-y-1">
                  {detectPaths.map((path, idx) => (
                    <div key={idx} className="flex items-center gap-2">
                      {pathStatuses[path] === true && <CheckCircle2 className="h-4 w-4 shrink-0 text-status-success" />}
                      {pathStatuses[path] === false && <XCircle className="h-4 w-4 shrink-0 text-status-error" />}
                      {pathStatuses[path] === undefined && <span className="h-4 w-4 shrink-0" />}
                      <Input className="h-9 flex-1 font-mono text-xs" value={path} onChange={(e) => {
                        const updated = [...detectPaths]
                        updated[idx] = e.target.value
                        setDetectPaths(updated)
                      }} />
                      <Button type="button" variant="ghost" size="icon" className="h-6 w-6 shrink-0" onClick={() => setDetectPaths(detectPaths.filter((_, i) => i !== idx))}>
                        <X className="h-3 w-3 text-text-muted" />
                      </Button>
                    </div>
                  ))}
                  <Input
                    className="h-9 font-mono text-xs"
                    value={pathInput}
                    onChange={(e) => setPathInput(e.target.value)}
                    onKeyDown={(e) => { if (e.key === 'Enter') { e.preventDefault(); addPath() } }}
                    placeholder="%LOCALAPPDATA%\Programs\Cursor\Cursor.exe"
                  />
                </div>
              </div>
            </div>
          </section>

          <button
            type="button"
            onClick={() => setShowAdvanced(!showAdvanced)}
            className="flex w-full items-center gap-2 text-sm text-text-secondary hover:text-text-primary"
          >
            {showAdvanced ? <ChevronDown className="h-4 w-4" /> : <ChevronRight className="h-4 w-4" />}
            {t('tools.advanced_settings')}
          </button>

          {showAdvanced && (
            <div className="space-y-4">
              <section className="rounded-lg border border-border bg-bg-card p-4">
                <div className="grid gap-4 md:grid-cols-2">
                  <div>
                    <Label htmlFor="tool-category">{t('tools.category')}</Label>
                    <Select
                      value={form.watch('category')}
                      onValueChange={handleCategoryChange}
                    >
                      <SelectTrigger id="tool-category"><SelectValue /></SelectTrigger>
                      <SelectContent>
                        <SelectItem value="editor">{t('tools.categories.editor')}</SelectItem>
                        <SelectItem value="terminal">{t('tools.categories.terminal')}</SelectItem>
                        <SelectItem value="assistant">{t('tools.categories.assistant')}</SelectItem>
                        <SelectItem value="manager">{t('tools.categories.manager')}</SelectItem>
                        <SelectItem value="other">{t('tools.categories.other')}</SelectItem>
                      </SelectContent>
                    </Select>
                  </div>
                  <div>
                    <Label htmlFor="tool-group">{t('tools.group')}</Label>
                    <Select value={form.watch('group_id') || 'none'} onValueChange={(value) => form.setValue('group_id', value)}>
                      <SelectTrigger id="tool-group"><SelectValue /></SelectTrigger>
                      <SelectContent>
                        <SelectItem value="none">{t('tools.no_group')}</SelectItem>
                        {groups.map((group) => <SelectItem key={group.id} value={group.id}>{group.name}</SelectItem>)}
                      </SelectContent>
                    </Select>
                  </div>
                </div>
                <div className="mt-4">
                  <Label htmlFor="tool-description">{t('tools.description')}</Label>
                  <Textarea id="tool-description" {...form.register('description')} rows={2} />
                </div>
                <div className="mt-4 grid gap-4 md:grid-cols-2">
                  <div>
                    <Label htmlFor="tool-homepage">{t('tools.homepage')}</Label>
                    <Input id="tool-homepage" {...form.register('homepage')} placeholder="https://..." />
                  </div>
                  <div>
                    <Label htmlFor="tool-icon-url">{t('tools.icon_url')}</Label>
                    <Input id="tool-icon-url" {...form.register('icon_value')} placeholder="https://.../icon.png" />
                  </div>
                </div>
              </section>

              <section className="rounded-lg border border-border bg-bg-card p-4">
                <div className="mb-2 flex items-center justify-between">
                  <Label className="text-sm font-medium">{t('tools.launch_args')}</Label>
                </div>
                <Input {...form.register('launch_args')} placeholder="--enable-features" />
                <div className="mt-3 grid gap-3 md:grid-cols-2">
                  <div>
                    <Label htmlFor="tool-executable-path" className="text-xs text-text-secondary">{t('tools.executable_path')}</Label>
                    <Input id="tool-executable-path" className="mt-1 font-mono text-xs" {...form.register('executable_path')} placeholder="C:\\Tools\\Cursor\\Cursor.exe" />
                  </div>
                  <div>
                    <Label htmlFor="tool-working-dir" className="text-xs text-text-secondary">{t('tools.working_dir')}</Label>
                    <Input id="tool-working-dir" className="mt-1 font-mono text-xs" {...form.register('working_dir')} placeholder="C:\\Tools\\Cursor" />
                  </div>
                </div>
              </section>

              <section className="rounded-lg border border-border bg-bg-card p-4">
                <div className="mb-2 flex items-center justify-between">
                  <Label className="text-sm font-medium">{t('tools.tags')}</Label>
                </div>
                <div className="space-y-3">
                  <div className="flex gap-2">
                    <Input value={tagInput} onChange={(e) => setTagInput(e.target.value)} onKeyDown={(e) => { if (e.key === 'Enter') { e.preventDefault(); addTag() } }} placeholder="AI, editor" />
                    <Button type="button" variant="outline" onClick={addTag}>{t('common.add')}</Button>
                  </div>
                  <div className="flex flex-wrap gap-1.5">
                    {[...(CATEGORY_TAGS[form.watch('category')] ?? []), ...COMMON_TAGS]
                      .filter((tag, index, list) => list.findIndex((item) => item.toLowerCase() === tag.toLowerCase()) === index)
                      .map((tag) => {
                        const selected = tags.some((item) => item.toLowerCase() === tag.toLowerCase())
                        return (
                          <button
                            key={tag}
                            type="button"
                            onClick={() => selected ? setTags(tags.filter((item) => item.toLowerCase() !== tag.toLowerCase())) : addTags([tag])}
                            className={`rounded-full border px-2.5 py-1 text-xs transition-colors ${
                              selected
                                ? 'border-brand-primary bg-brand-primary/10 text-brand-primary'
                                : 'border-border text-text-muted hover:border-brand-primary/40 hover:text-text-primary'
                            }`}
                          >
                            {tag}
                          </button>
                        )
                      })}
                  </div>
                </div>
                {tags.length > 0 && (
                  <div className="mt-3 flex flex-wrap gap-1">
                    {tags.map((tag) => (
                      <Badge key={tag} variant="secondary" className="gap-1">
                        {tag}
                        <button type="button" onClick={() => setTags(tags.filter((t) => t !== tag))}>
                          <X className="h-3 w-3" />
                        </button>
                      </Badge>
                    ))}
                  </div>
                )}
              </section>

              <section className="rounded-lg border border-border bg-bg-card p-4">
                <div className="mb-2 flex items-center justify-between">
                  <Label className="text-sm font-medium">{t('tools.install_method')}</Label>
                  <Button type="button" variant="ghost" size="sm" onClick={addMethod}>
                    <Plus className="mr-1 h-3 w-3" />{t('tools.add_method')}
                  </Button>
                </div>
                <div className="space-y-2">
                  {methods.map((method, idx) => (
                    <div key={method.id} className="rounded-lg border border-border p-3">
                      <div className="mb-3 flex items-start justify-between gap-3">
                        <div className="grid flex-1 gap-2 sm:grid-cols-[8rem_8rem]">
                          <Select value={method.type} onValueChange={(v) => updateMethod(idx, 'type', v)}>
                            <SelectTrigger className="h-9 text-xs"><SelectValue /></SelectTrigger>
                            <SelectContent>
                              <SelectItem value="winget">winget</SelectItem>
                              <SelectItem value="brew">brew</SelectItem>
                              <SelectItem value="download">download</SelectItem>
                              <SelectItem value="extract">extract</SelectItem>
                              <SelectItem value="manual">manual</SelectItem>
                            </SelectContent>
                          </Select>
                          <Select value={method.platform} onValueChange={(v) => updateMethod(idx, 'platform', v)}>
                            <SelectTrigger className="h-9 text-xs"><SelectValue /></SelectTrigger>
                            <SelectContent>
                              <SelectItem value="win32">{t('tools.platform_windows')}</SelectItem>
                              <SelectItem value="darwin">{t('tools.platform_macos')}</SelectItem>
                              <SelectItem value="linux">{t('tools.platform_linux')}</SelectItem>
                              <SelectItem value="any">{t('tools.platform_any')}</SelectItem>
                            </SelectContent>
                          </Select>
                        </div>
                        <Button type="button" variant="ghost" size="icon" className="h-6 w-6" onClick={() => removeMethod(idx)}>
                          <Trash2 className="h-3 w-3 text-text-muted" />
                        </Button>
                      </div>
                      {(method.type === 'winget' || method.type === 'brew') && (
                        <Input className="h-9 text-sm" placeholder={t('tools.placeholder_package')} value={method.package} onChange={(e) => updateMethod(idx, 'package', e.target.value)} />
                      )}
                      {method.type === 'download' && (
                        <div className="grid gap-2 md:grid-cols-3">
                          <Input className="h-9 text-sm" placeholder={t('tools.placeholder_download_url')} value={method.url} onChange={(e) => updateMethod(idx, 'url', e.target.value)} />
                          <Input className="h-9 text-sm" placeholder={t('tools.placeholder_install_args')} value={method.installArgs} onChange={(e) => updateMethod(idx, 'installArgs', e.target.value)} />
                          <Input className="h-9 text-sm" placeholder={t('tools.placeholder_sha256', { defaultValue: 'SHA-256 checksum (required)' })} value={method.sha256} onChange={(e) => updateMethod(idx, 'sha256', e.target.value)} />
                        </div>
                      )}
                      {method.type === 'extract' && (
                        <div className="grid gap-2 md:grid-cols-3">
                          <Input className="h-9 text-sm" placeholder={t('tools.placeholder_archive_url')} value={method.url} onChange={(e) => updateMethod(idx, 'url', e.target.value)} />
                          <Input className="h-9 text-sm" placeholder={t('tools.placeholder_dest_dir')} value={method.destination} onChange={(e) => updateMethod(idx, 'destination', e.target.value)} />
                          <Input className="h-9 text-sm" placeholder={t('tools.placeholder_sha256', { defaultValue: 'SHA-256 checksum (required)' })} value={method.sha256} onChange={(e) => updateMethod(idx, 'sha256', e.target.value)} />
                        </div>
                      )}
                    </div>
                  ))}
                </div>
              </section>
            </div>
          )}

          <DialogFooter>
            <Button type="button" variant="outline" onClick={onClose}>
              {t('common.cancel')}
            </Button>
            <Button type="submit" disabled={submitting}>
              {submitting ? '...' : t('common.save')}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  )
}
