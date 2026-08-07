import { MapPin, FileText, Folder } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { cn } from '@/lib/utils'
import type { ProjectSkill } from '../../types/workspace'

interface SkillNodeProps {
  skill: ProjectSkill
  selected: boolean
  showRoot: boolean
  onSelect: (skill: ProjectSkill) => void
  onReveal: (skill: ProjectSkill) => void
}

export function SkillNode({ skill, selected, showRoot, onSelect, onReveal }: SkillNodeProps) {
  const sourcePath = skill.relativeToProject.replaceAll(String.fromCharCode(92), '/')

  return (
    <button
      type="button"
      className={cn(
        'flex w-full items-center gap-2 rounded-md px-3 py-2 text-left transition-colors duration-200 hover:bg-bg-hover focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-brand-primary',
        selected && 'bg-brand-primary/10 text-brand-primary',
      )}
      aria-label={`选择 Skill ${skill.skillFolderName}`}
      aria-pressed={selected}
      onClick={() => onSelect(skill)}
    >
      <Folder className="h-4 w-4 shrink-0 text-status-success" aria-hidden="true" />
      <span className="min-w-0 flex-1 truncate text-sm font-medium">{skill.skillFolderName}</span>
      {skill.skillDisplayName !== skill.skillFolderName && (
        <span className="max-w-40 truncate text-xs text-text-muted">{skill.skillDisplayName}</span>
      )}
      {showRoot && <span className="max-w-48 truncate text-xs text-text-muted">来源：{sourcePath}</span>}
      <Button
        type="button"
        variant="ghost"
        size="icon"
        className="shrink-0"
        title={`定位 ${skill.skillFolderName}`}
        aria-label={`定位 Skill ${skill.skillFolderName}`}
        onClick={(event) => {
          event.stopPropagation()
          onReveal(skill)
        }}
      >
        <MapPin className="h-4 w-4" />
      </Button>
      <FileText className="h-4 w-4 shrink-0 text-text-muted" aria-label="SKILL.md" />
    </button>
  )
}