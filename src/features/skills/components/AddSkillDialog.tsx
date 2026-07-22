import { useState } from 'react'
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
import { X } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import type { Skill, CreateSkillPayload } from '../types'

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
        source_root: editingSkill?.source_root,
        source_relative_path: editingSkill?.source_relative_path,
        source_health: editingSkill?.source_health,
        last_scanned_at: editingSkill?.last_scanned_at,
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
            <Label>源路径</Label>
            <Input value={sourcePath} readOnly />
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
