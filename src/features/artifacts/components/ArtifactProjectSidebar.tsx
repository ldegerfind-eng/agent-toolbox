import { FolderKanban, Inbox, LayoutGrid, Pencil, Plus, Trash2 } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { cn } from '@/lib/utils'
import type { ArtifactCopy } from '../copy'
import type { ArtifactProject } from '../types'

export type ProjectSelection = 'all' | 'unclassified' | string

export default function ArtifactProjectSidebar({
  projects,
  selected,
  copy,
  onSelect,
  onCreate,
  onEdit,
  onDelete,
}: {
  projects: ArtifactProject[]
  selected: ProjectSelection
  copy: ArtifactCopy
  onSelect: (value: ProjectSelection) => void
  onCreate: () => void
  onEdit: (project: ArtifactProject) => void
  onDelete: (project: ArtifactProject) => void
}) {
  return (
    <aside className="rounded-lg border border-border bg-bg-card p-3">
      <div className="mb-3 flex items-center justify-between gap-2">
        <div>
          <h2 className="font-semibold text-text-primary">{copy.projectsTitle}</h2>
          <p className="text-xs text-text-muted">{copy.projectCount(projects.length)}</p>
        </div>
        <Button type="button" size={projects.length === 0 ? 'sm' : 'icon'} variant="outline" aria-label={copy.createProject} onClick={onCreate}>
          <Plus className="h-4 w-4" />
          {projects.length === 0 && copy.createProject}
        </Button>
      </div>
      <nav className="space-y-1" aria-label={copy.projectNavigation}>
        <ProjectButton active={selected === 'all'} icon={LayoutGrid} label={copy.allArtifacts} onClick={() => onSelect('all')} />
        <ProjectButton active={selected === 'unclassified'} icon={Inbox} label={copy.unclassified} onClick={() => onSelect('unclassified')} />
        {projects.map((project) => (
          <div key={project.id} className={cn('group flex items-center rounded-md', selected === project.id && 'bg-bg-hover')}>
            <button
              type="button"
              aria-pressed={selected === project.id}
              className="flex min-h-11 min-w-0 flex-1 items-center gap-2 px-3 text-left text-sm text-text-secondary"
              onClick={() => onSelect(project.id)}
            >
              <span className="h-3 w-3 shrink-0 rounded-full" style={{ backgroundColor: project.color }} />
              <span className="truncate">{project.name}</span>
            </button>
            <Button type="button" variant="ghost" size="icon" className="h-9 w-9" aria-label={`${copy.editProject} ${project.name}`} onClick={() => onEdit(project)}>
              <Pencil className="h-3.5 w-3.5" />
            </Button>
            <Button type="button" variant="ghost" size="icon" className="h-9 w-9" aria-label={`${copy.deleteProject} ${project.name}`} onClick={() => onDelete(project)}>
              <Trash2 className="h-3.5 w-3.5 text-status-error" />
            </Button>
          </div>
        ))}
      </nav>
    </aside>
  )
}

function ProjectButton({ active, icon: Icon, label, onClick }: {
  active: boolean
  icon: typeof FolderKanban
  label: string
  onClick: () => void
}) {
  return (
    <button
      type="button"
      aria-pressed={active}
      className={cn('flex min-h-11 w-full items-center gap-2 rounded-md px-3 text-left text-sm text-text-secondary hover:bg-bg-hover', active && 'bg-bg-hover font-medium text-text-primary')}
      onClick={onClick}
    >
      <Icon className="h-4 w-4" />
      {label}
    </button>
  )
}
