import { useEffect, useId, useState } from 'react'
import { open as openDialog } from '@tauri-apps/plugin-dialog'
import { FolderPlus, FolderSearch, Trash2 } from 'lucide-react'
import { toast } from 'sonner'
import { Button } from '@/components/ui/button'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Switch } from '@/components/ui/switch'
import type { ArtifactCategory, ArtifactScanRootInput, ArtifactPreferences, ArtifactProject } from '../types'
import type { ArtifactCopy } from '../copy'

const categoryValues: ArtifactCategory[] = ['image', 'document', 'code', 'data', 'archive']

interface Props {
  open: boolean
  preferences: ArtifactPreferences
  copy: ArtifactCopy
  busy: boolean
  desktopAvailable: boolean
  projects?: ArtifactProject[]
  onOpenChange: (open: boolean) => void
  onSave: (roots: ArtifactScanRootInput[]) => Promise<void>
}

export default function ArtifactRootsDialog({
  open,
  preferences,
  copy,
  busy,
  desktopAvailable,
  projects = [],
  onOpenChange,
  onSave,
}: Props) {
  const listId = useId()
  const [roots, setRoots] = useState<ArtifactScanRootInput[]>([])
  const categoryOptions: { value: ArtifactCategory; label: string }[] = [
    { value: 'image', label: copy.imageCategory },
    { value: 'document', label: copy.documentCategory },
    { value: 'code', label: copy.codeCategory },
    { value: 'data', label: copy.dataCategory },
    { value: 'archive', label: copy.archiveCategory },
  ]
  const sourcePresets = ['Codex', 'Claude', 'Cursor', 'ChatGPT', 'OpenCode', 'Windsurf', copy.sharedSource, copy.unknownSource]

  useEffect(() => {
    if (open) {
      setRoots(preferences.roots.map(({ id, path, source, enabled, categories, projectId }) => ({
        id,
        path,
        source,
        enabled,
        categories: [...categories],
        projectId,
      })))
    }
  }, [open, preferences])

  const chooseDirectory = async (replaceIndex?: number) => {
    if (!desktopAvailable) {
      toast.error(copy.desktopUnavailable)
      return
    }
    try {
      const selected = await openDialog({ directory: true, multiple: false })
      if (!selected || typeof selected !== 'string') return
      setRoots((current) => {
        if (replaceIndex !== undefined) {
          return current.map((root, index) => index === replaceIndex ? { ...root, path: selected } : root)
        }
        if (current.some((root) => root.path.toLowerCase() === selected.toLowerCase())) return current
        return [...current, {
          path: selected,
          source: 'Codex',
          enabled: true,
          categories: [...categoryValues],
        }]
      })
    } catch {
      toast.error(copy.desktopUnavailable)
    }
  }

  const updateRoot = (index: number, patch: Partial<ArtifactScanRootInput>) => {
    setRoots((current) => current.map((root, rootIndex) => rootIndex === index ? { ...root, ...patch } : root))
  }

  const toggleCategory = (index: number, category: ArtifactCategory) => {
    const root = roots[index]
    updateRoot(index, {
      categories: root.categories.includes(category)
        ? root.categories.filter((value) => value !== category)
        : [...root.categories, category],
    })
  }

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-h-[88vh] max-w-3xl overflow-hidden p-0">
        <DialogHeader className="border-b border-border px-6 py-5">
          <DialogTitle className="flex items-center gap-2">
            <FolderSearch className="h-5 w-5 text-brand-primary" aria-hidden="true" />
            {copy.rootsTitle}
          </DialogTitle>
          <DialogDescription>{copy.rootsBody}</DialogDescription>
        </DialogHeader>
        <div className="max-h-[58vh] space-y-3 overflow-y-auto px-6 py-1">
          {roots.map((root, index) => (
            <section key={root.id ?? `${root.path}-${index}`} className="rounded-lg border border-border bg-bg-card p-4">
              <div className="flex flex-col gap-3 sm:flex-row sm:items-start">
                <div className="min-w-0 flex-1">
                  <p className="truncate font-mono text-xs text-text-secondary" title={root.path}>{root.path}</p>
                  <div className="mt-3 grid gap-3 sm:grid-cols-[minmax(0,1fr)_auto]">
                    <div>
                      <Label htmlFor={`${listId}-source-${index}`}>{copy.source}</Label>
                      <Input
                        id={`${listId}-source-${index}`}
                        className="mt-1"
                        list={`${listId}-sources`}
                        value={root.source}
                        placeholder={copy.sourcePlaceholder}
                        onChange={(event) => updateRoot(index, { source: event.target.value })}
                      />
                    </div>
                    <div className="flex items-end gap-2 pb-2">
                      <Switch
                        id={`${listId}-enabled-${index}`}
                        checked={root.enabled}
                        onCheckedChange={(enabled) => updateRoot(index, { enabled })}
                      />
                      <Label htmlFor={`${listId}-enabled-${index}`}>{copy.enabled}</Label>
                    </div>
                  </div>
                  <fieldset className="mt-3">
                    <legend className="text-sm font-medium text-text-primary">{copy.categories}</legend>
                    <div className="mt-2 flex flex-wrap gap-2">
                      {categoryOptions.map((option) => (
                        <label key={option.value} className="flex min-h-9 cursor-pointer items-center gap-2 rounded-md border border-border px-3 text-sm text-text-secondary transition-colors hover:bg-bg-hover">
                          <input
                            type="checkbox"
                            checked={root.categories.includes(option.value)}
                            onChange={() => toggleCategory(index, option.value)}
                          />
                          {option.label}
                        </label>
                      ))}
                    </div>
                  </fieldset>
                  <label className="mt-3 block text-sm font-medium text-text-primary">
                    {copy.rootProject}
                    <select
                      aria-label={copy.rootProject}
                      value={root.projectId ?? ''}
                      onChange={(event) => updateRoot(index, { projectId: event.target.value || undefined })}
                      className="mt-1 h-10 w-full rounded-md border border-border bg-bg-base px-3 text-sm text-text-secondary"
                    >
                      <option value="">{copy.unclassified}</option>
                      {projects.map((project) => <option key={project.id} value={project.id}>{project.name}</option>)}
                    </select>
                  </label>
                </div>
                <div className="flex shrink-0 gap-1">
                  <Button type="button" variant="ghost" size="icon" title={copy.chooseDifferent} aria-label={copy.chooseDifferent} onClick={() => void chooseDirectory(index)}>
                    <FolderSearch className="h-4 w-4" />
                  </Button>
                  <Button type="button" variant="ghost" size="icon" title={copy.removeRoot} aria-label={copy.removeRoot} onClick={() => setRoots((current) => current.filter((_, rootIndex) => rootIndex !== index))}>
                    <Trash2 className="h-4 w-4 text-status-error" />
                  </Button>
                </div>
              </div>
            </section>
          ))}
          {roots.length === 0 && (
            <div className="rounded-lg border border-dashed border-border px-5 py-10 text-center text-sm text-text-muted">
              {copy.noRootsBody}
            </div>
          )}
        </div>
        <datalist id={`${listId}-sources`}>
          {sourcePresets.map((source) => <option key={source} value={source} />)}
        </datalist>
        <DialogFooter className="border-t border-border px-6 py-4">
          <Button type="button" variant="outline" onClick={() => void chooseDirectory()} disabled={busy || !desktopAvailable}>
            <FolderPlus className="mr-1 h-4 w-4" />{copy.addRoot}
          </Button>
          <div className="flex-1" />
          <Button type="button" variant="outline" onClick={() => onOpenChange(false)} disabled={busy}>{copy.cancel}</Button>
          <Button
            type="button"
            onClick={() => void onSave(roots)}
            disabled={!desktopAvailable || busy || roots.some((root) => !root.source.trim() || root.categories.length === 0)}
          >
            {copy.saveRoots}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
