import { useEffect, useState } from 'react'
import { ExternalLink, FolderOpen, Heart, ImageOff, LoaderCircle } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import type { ArtifactCopy } from '../copy'
import type { ArtifactPreviewState } from '../useArtifactPreview'
import type { Artifact, ArtifactProject } from '../types'

export default function ArtifactDetail({
  artifact,
  projects,
  copy,
  busy,
  preview,
  desktopAvailable,
  onOpenChange,
  onLoadPreview,
  onOpen,
  onReveal,
  onSave,
}: {
  artifact: Artifact | null
  projects: ArtifactProject[]
  copy: ArtifactCopy
  busy: boolean
  preview: ArtifactPreviewState
  desktopAvailable: boolean
  onOpenChange: (open: boolean) => void
  onLoadPreview: () => void
  onOpen: () => void
  onReveal: () => void
  onSave: (metadata: { projectId?: string; tags: string[]; note: string; isFavorite: boolean }) => Promise<void>
}) {
  const [projectId, setProjectId] = useState('')
  const [tags, setTags] = useState('')
  const [note, setNote] = useState('')
  const [favorite, setFavorite] = useState(false)
  const statusLabels = {
    healthy: copy.healthy,
    missing: copy.missing,
    inaccessible: copy.inaccessible,
    type_changed: copy.typeChanged,
  }
  useEffect(() => {
    if (!artifact) return
    setProjectId(artifact.projectId ?? '')
    setTags((artifact.tags ?? []).join(', '))
    setNote(artifact.note ?? '')
    setFavorite(Boolean(artifact.isFavorite))
  }, [artifact])

  useEffect(() => {
    if (!artifact || artifact.category !== 'image' || preview.status !== 'idle') return
    onLoadPreview()
  }, [artifact, onLoadPreview, preview.status])

  return (
    <Dialog open={artifact !== null} onOpenChange={onOpenChange}>
      <DialogContent className="max-h-[90vh] max-w-2xl overflow-y-auto">
        <DialogHeader>
          <DialogTitle>{artifact?.name}</DialogTitle>
          <DialogDescription>{copy.metadataLocalOnly}</DialogDescription>
        </DialogHeader>
        {artifact?.category === 'image' && (
          <div className="rounded-lg border border-border bg-bg-hover/30 p-3">
            {preview.status === 'ready' ? <img src={preview.dataUrl} alt={artifact.name} className="mx-auto max-h-72 max-w-full object-contain" /> : (
              <div className="flex min-h-32 flex-col items-center justify-center gap-3 text-sm text-text-muted" role="status">
                {preview.status === 'loading' ? <LoaderCircle className="h-8 w-8 animate-spin motion-reduce:animate-none" /> : <ImageOff className="h-8 w-8" />}
                <div className="flex flex-col items-center gap-2 text-center">
                  <span>{previewMessage(copy, preview)}</span>
                  {preview.status !== 'loading' && <Button variant="outline" onClick={onLoadPreview}>{preview.status === 'idle' ? copy.loadImagePreview : copy.retryImagePreview}</Button>}
                </div>
              </div>
            )}
          </div>
        )}
        <dl className="grid gap-2 rounded-md bg-bg-hover/40 p-3 text-sm">
          <div><dt className="text-text-muted">{copy.path}</dt><dd className="break-all font-mono text-xs text-text-secondary">{artifact?.path}</dd></div>
          <div><dt className="text-text-muted">{copy.sourceAndStatus}</dt><dd>{artifact?.source} · {artifact ? statusLabels[artifact.status] : ''}</dd></div>
          <div><dt className="text-text-muted">{copy.sizeAndModified}</dt><dd>{artifact?.sizeBytes} B · {artifact?.modifiedAt}</dd></div>
        </dl>
        <div className="flex flex-wrap gap-2">
          <Button
            type="button"
            variant="outline"
            disabled={busy || !desktopAvailable || artifact?.status !== 'healthy'}
            onClick={onOpen}
          >
            <ExternalLink className="mr-1 h-4 w-4" />{copy.open}
          </Button>
          <Button
            type="button"
            variant="outline"
            disabled={busy || !desktopAvailable || artifact?.status !== 'healthy'}
            onClick={onReveal}
          >
            <FolderOpen className="mr-1 h-4 w-4" />{copy.reveal}
          </Button>
        </div>
        <label className="text-sm text-text-secondary">{copy.project}
          <select value={projectId} onChange={(event) => setProjectId(event.target.value)} className="mt-1 h-11 w-full rounded-md border border-border bg-bg-base px-3">
            <option value="">{copy.unclassified}</option>
            {projects.map((project) => <option key={project.id} value={project.id}>{project.name}</option>)}
          </select>
        </label>
        <label className="text-sm text-text-secondary">{copy.tagsLabel}
          <Input value={tags} maxLength={395} onChange={(event) => setTags(event.target.value)} className="mt-1" />
        </label>
        <label className="text-sm text-text-secondary">{copy.note}
          <textarea value={note} maxLength={2000} onChange={(event) => setNote(event.target.value)} className="mt-1 min-h-24 w-full rounded-md border border-border bg-bg-base p-3 text-sm" />
        </label>
        <Button type="button" variant={favorite ? 'default' : 'outline'} onClick={() => setFavorite((value) => !value)}>
          <Heart className="mr-1 h-4 w-4" fill={favorite ? 'currentColor' : 'none'} />{favorite ? copy.favorited : copy.favorite}
        </Button>
        <DialogFooter>
          <Button variant="outline" onClick={() => onOpenChange(false)} disabled={busy}>{copy.cancel}</Button>
          <Button disabled={busy} onClick={() => void onSave({
            projectId: projectId || undefined,
            tags: tags.split(',').map((tag) => tag.trim()).filter(Boolean),
            note,
            isFavorite: favorite,
          })}>{copy.saveMetadata}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

function previewMessage(copy: ArtifactCopy, preview: ArtifactPreviewState) {
  if (preview.status === 'loading') return copy.imagePreviewLoading
  if (preview.status === 'failed') return copy.imagePreviewFailed
  if (preview.status !== 'unavailable') return copy.imagePreviewIdle
  const messages = {
    missing: copy.imagePreviewMissing,
    inaccessible: copy.imagePreviewInaccessible,
    type_changed: copy.imagePreviewTypeChanged,
    not_image: copy.imagePreviewUnsupported,
    unsupported_format: copy.imagePreviewUnsupported,
    content_mismatch: copy.imagePreviewContentMismatch,
    too_large: copy.imagePreviewTooLarge,
    read_failed: copy.imagePreviewReadFailed,
  }
  return messages[preview.reason]
}
