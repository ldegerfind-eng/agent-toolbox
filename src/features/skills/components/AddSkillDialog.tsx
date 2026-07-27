import { useCallback, useEffect, useState } from 'react'
import { useForm } from 'react-hook-form'
import { zodResolver } from '@hookform/resolvers/zod'
import { z } from 'zod'
import {
  Dialog, DialogContent, DialogHeader, DialogTitle, DialogFooter,
} from '@/components/ui/dialog'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Textarea } from '@/components/ui/textarea'
import { Label } from '@/components/ui/label'
import {
  Select, SelectContent, SelectItem, SelectTrigger, SelectValue,
} from '@/components/ui/select'
import { Badge } from '@/components/ui/badge'
import { FolderSearch, X } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import { open as openDialog } from '@tauri-apps/plugin-dialog'
import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow'
import { toast } from 'sonner'
import type { Skill, CreateSkillPayload, SkillPathInspection } from '../types'
import { inspectSkillPath } from '../services/skillsApi'

const schema = z.object({
  name: z.string().min(1, 'Name is required'),
  description: z.string().optional(),
  source_type: z.string(),
  source_url: z.string().optional(),
  source_branch: z.string().optional(),
  central_path: z.string().optional(),
  target_path: z.string().optional(),
  notes: z.string().optional(),
})

type FormData = z.infer<typeof schema>

interface Props {
  open: boolean
  onClose: () => void
  onSubmit: (payload: CreateSkillPayload) => Promise<void>
  editingSkill?: Skill | null
}

export default function AddSkillDialog({ open, onClose, onSubmit, editingSkill }: Props) {
  const { t } = useTranslation()
  const [tags, setTags] = useState<string[]>(editingSkill?.tags || [])
  const [tagInput, setTagInput] = useState('')
  const [submitting, setSubmitting] = useState(false)
  const [dragging, setDragging] = useState(false)
  const [inspectedSkill, setInspectedSkill] = useState<SkillPathInspection | null>(null)

  const form = useForm<FormData>({
    resolver: zodResolver(schema),
    defaultValues: {
      name: editingSkill?.name || '',
      description: editingSkill?.description || '',
      source_type: editingSkill?.source_type || 'local',
      source_url: editingSkill?.source_url || '',
      source_branch: editingSkill?.source_branch || 'main',
      central_path: editingSkill?.central_path || '',
      target_path: editingSkill?.target_path || '',
      notes: editingSkill?.notes || '',
    },
  })

  const handleSubmit = async (data: FormData) => {
    setSubmitting(true)
    try {
      await onSubmit({
        ...data,
        tags,
        source_root: inspectedSkill?.source_root ?? editingSkill?.source_root,
        source_relative_path: inspectedSkill?.source_relative_path ?? editingSkill?.source_relative_path,
        source_health: inspectedSkill?.source_health ?? editingSkill?.source_health,
        last_scanned_at: inspectedSkill?.last_scanned_at ?? editingSkill?.last_scanned_at,
      })
      onClose()
    } finally {
      setSubmitting(false)
    }
  }

  const addTag = () => {
    const value = tagInput.trim()
    if (value && !tags.includes(value)) setTags([...tags, value])
    setTagInput('')
  }

  const applySkillPath = useCallback(async (path: string) => {
    const inspection = await inspectSkillPath(path)
    form.setValue('name', inspection.name, { shouldValidate: true })
    form.setValue('description', inspection.description ?? '')
    form.setValue('source_type', 'local')
    form.setValue('source_url', '')
    form.setValue('source_branch', 'main')
    form.setValue('central_path', inspection.central_path)
    form.setValue('target_path', inspection.target_path)
    setTags(inspection.tags)
    setInspectedSkill(inspection)
    toast.success(`已识别 "${inspection.name}"`)
  }, [form])

  useEffect(() => {
    if (!open) return
    form.reset({
      name: editingSkill?.name || '',
      description: editingSkill?.description || '',
      source_type: editingSkill?.source_type || 'local',
      source_url: editingSkill?.source_url || '',
      source_branch: editingSkill?.source_branch || 'main',
      central_path: editingSkill?.central_path || '',
      target_path: editingSkill?.target_path || '',
      notes: editingSkill?.notes || '',
    })
    setTags(editingSkill?.tags || [])
    setTagInput('')
    setDragging(false)
    setInspectedSkill(null)
  }, [editingSkill, form, open])

  useEffect(() => {
    if (!open || editingSkill) return
    let unlisten: Promise<() => void> | null = null
    try {
      unlisten = getCurrentWebviewWindow().onDragDropEvent(async (event) => {
        if (event.payload.type === 'over') {
          setDragging(true)
        } else if (event.payload.type === 'drop') {
          setDragging(false)
          const [path] = event.payload.paths
          if (!path) return
          try {
            await applySkillPath(path)
          } catch (error) {
            toast.error(String(error))
          }
        } else {
          setDragging(false)
        }
      })
    } catch {
      // Tauri drag events are not available in browser tests.
    }
    return () => { unlisten?.then((fn) => fn()).catch(() => {}) }
  }, [applySkillPath, editingSkill, open])

  const browseSkillPath = async () => {
    try {
      const selected = await openDialog({ directory: true, multiple: false })
      if (selected && typeof selected === 'string') await applySkillPath(selected)
    } catch (error) {
      toast.error(String(error))
    }
  }

  const sourceType = form.watch('source_type')
  const sourcePath = getSkillSourcePath(editingSkill, form.watch('central_path'))
  const targetPath = form.watch('target_path')

  return (
    <Dialog open={open} onOpenChange={onClose}>
      <DialogContent className="max-w-lg">
        <DialogHeader>
          <DialogTitle>{editingSkill ? t('skills.edit_skill') : t('skills.add_skill')}</DialogTitle>
        </DialogHeader>

        <form onSubmit={form.handleSubmit(handleSubmit)} className="space-y-4">
          <div>
            <Label>{t('skills.name')} *</Label>
            <Input {...form.register('name')} placeholder="my-code-review-skill" />
          </div>
          <div>
            <Label>{t('skills.description')}</Label>
            <Textarea {...form.register('description')} rows={2} placeholder="AI-powered code review skill" />
          </div>

          <div className="grid grid-cols-2 gap-3">
            <div>
              <Label>{t('skills.source_type')}</Label>
              <Select value={form.watch('source_type')} onValueChange={(value) => form.setValue('source_type', value)}>
                <SelectTrigger><SelectValue /></SelectTrigger>
                <SelectContent>
                  <SelectItem value="local">{t('skills.local')}</SelectItem>
                  <SelectItem value="git">{t('skills.git')}</SelectItem>
                  <SelectItem value="central">中央技能库</SelectItem>
                </SelectContent>
              </Select>
            </div>
            <div>
              <Label>{t('skills.branch')}</Label>
              <Input {...form.register('source_branch')} placeholder="main" />
            </div>
          </div>

          {sourceType === 'git' && (
            <div>
              <Label>{t('skills.git_url')}</Label>
              <Input {...form.register('source_url')} placeholder="https://github.com/user/skill-repo" />
            </div>
          )}

          <div>
            <div className="flex items-center justify-between">
              <Label>源路径</Label>
              {!editingSkill && (
                <Button
                  type="button"
                  variant="ghost"
                  size="icon"
                  title="选择 Skill 文件夹自动识别"
                  aria-label="选择 Skill 文件夹自动识别"
                  onClick={() => void browseSkillPath()}
                >
                  <FolderSearch className="h-4 w-4" />
                </Button>
              )}
            </div>
            <Input
              value={sourcePath}
              readOnly
              className={dragging ? 'border-brand-primary bg-brand-primary/5 ring-2 ring-brand-primary/30' : undefined}
            />
          </div>
          <div>
            <Label>目标路径</Label>
            <Input value={targetPath || ''} readOnly />
          </div>

          <div>
            <Label>{t('skills.tags')}</Label>
            <div className="flex gap-2">
              <Input
                value={tagInput}
                onChange={(event) => setTagInput(event.target.value)}
                onKeyDown={(event) => {
                  if (event.key === 'Enter') {
                    event.preventDefault()
                    addTag()
                  }
                }}
                placeholder="code-review"
              />
              <Button type="button" variant="outline" onClick={addTag}>{t('common.add')}</Button>
            </div>
            {tags.length > 0 && (
              <div className="mt-2 flex flex-wrap gap-1">
                {tags.map((tag) => (
                  <Badge key={tag} variant="secondary" className="gap-1">
                    {tag}
                    <button type="button" onClick={() => setTags(tags.filter((item) => item !== tag))}>
                      <X className="h-3 w-3" />
                    </button>
                  </Badge>
                ))}
              </div>
            )}
          </div>

          <div>
            <Label>{t('skills.notes_label')}</Label>
            <Textarea {...form.register('notes')} rows={2} />
          </div>

          <DialogFooter>
            <Button type="button" variant="outline" onClick={onClose}>{t('common.cancel')}</Button>
            <Button type="submit" disabled={submitting}>{submitting ? '...' : t('common.save')}</Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  )
}

function getSkillSourcePath(skill: Skill | null | undefined, fallbackPath?: string) {
  if (skill?.source_root) {
    return `${skill.source_root}${skill.source_relative_path ? `/${skill.source_relative_path}` : ''}`
  }
  return skill?.source_url || skill?.central_path || fallbackPath || ''
}
