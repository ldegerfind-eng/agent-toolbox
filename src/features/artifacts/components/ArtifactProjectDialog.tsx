import { useEffect, useState } from 'react'
import { Button } from '@/components/ui/button'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import type { ArtifactCopy } from '../copy'
import type { ArtifactProject, ArtifactProjectInput } from '../types'

export default function ArtifactProjectDialog({
  open,
  project,
  copy,
  busy,
  onOpenChange,
  onSave,
}: {
  open: boolean
  project: ArtifactProject | null
  copy: ArtifactCopy
  busy: boolean
  onOpenChange: (open: boolean) => void
  onSave: (input: ArtifactProjectInput) => Promise<void>
}) {
  const [name, setName] = useState('')
  const [description, setDescription] = useState('')
  const [color, setColor] = useState('#64748B')
  useEffect(() => {
    if (!open) return
    setName(project?.name ?? '')
    setDescription(project?.description ?? '')
    setColor(project?.color ?? '#64748B')
  }, [open, project])
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{project ? copy.editProjectTitle : copy.createProject}</DialogTitle>
          <DialogDescription>{copy.projectDialogBody}</DialogDescription>
        </DialogHeader>
        <div className="space-y-4">
          <div><Label htmlFor="artifact-project-name">{copy.projectName}</Label><Input id="artifact-project-name" maxLength={80} value={name} onChange={(event) => setName(event.target.value)} /></div>
          <div>
            <Label htmlFor="artifact-project-description">{copy.description}</Label>
            <textarea id="artifact-project-description" maxLength={500} value={description} onChange={(event) => setDescription(event.target.value)} className="mt-1 min-h-24 w-full rounded-md border border-border bg-bg-base p-3 text-sm text-text-primary" />
          </div>
          <div><Label htmlFor="artifact-project-color">{copy.displayColor}</Label><Input id="artifact-project-color" type="color" value={color} onChange={(event) => setColor(event.target.value)} className="mt-1 h-11 w-24 p-1" /></div>
        </div>
        <DialogFooter>
          <Button variant="outline" onClick={() => onOpenChange(false)} disabled={busy}>{copy.cancel}</Button>
          <Button onClick={() => void onSave({ name, description, color })} disabled={busy || !name.trim()}>{copy.save}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
