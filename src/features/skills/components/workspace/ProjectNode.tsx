import { ChevronDown, FolderOpen } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { cn } from '@/lib/utils'
import type { ProjectSkill, ProjectToolGroup, ProjectWorkspace, ToolSkillRoot } from '../../types/workspace'
import { ToolGroupNode } from './ToolGroupNode'

interface ProjectNodeProps {
  project: ProjectWorkspace
  expanded: boolean
  expandedToolGroupIds: Set<string>
  expandedRootIds: Set<string>
  selectedSkillId?: string
  groupByRoot: boolean
  onToggleProject: (projectId: string) => void
  onToggleToolGroup: (groupId: string) => void
  onToggleRoot: (rootId: string) => void
  onSelectSkill: (skill: ProjectSkill) => void
  onRevealSkill: (skill: ProjectSkill) => void
  onOpenProject: (project: ProjectWorkspace) => void
  onOpenRoot: (root: ToolSkillRoot) => void
  onChooseRoot: (group: ProjectToolGroup) => void
}

export function ProjectNode({
  project,
  expanded,
  expandedToolGroupIds,
  expandedRootIds,
  selectedSkillId,
  groupByRoot,
  onToggleProject,
  onToggleToolGroup,
  onToggleRoot,
  onSelectSkill,
  onRevealSkill,
  onOpenProject,
  onOpenRoot,
  onChooseRoot,
}: ProjectNodeProps) {
  return (
    <section className="overflow-hidden rounded-lg border border-border bg-bg-base">
      <div className="flex items-center gap-1 bg-bg-hover px-2 py-1">
        <button
          type="button"
          className="flex min-w-0 flex-1 cursor-pointer items-center gap-3 px-2 py-2 text-left transition-colors duration-200 hover:text-brand-primary focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-brand-primary"
          aria-label={`${expanded ? '收起' : '展开'}项目 ${project.projectName}`}
          aria-expanded={expanded}
          onClick={() => onToggleProject(project.projectId)}
        >
          <ChevronDown className={cn('h-4 w-4 shrink-0 transition-transform duration-200', !expanded && '-rotate-90')} />
          <FolderOpen className="h-5 w-5 shrink-0 text-brand-primary" />
          <span className="min-w-0 flex-1 truncate font-semibold text-text-primary">{project.projectName}</span>
          <span className="rounded bg-bg-base px-2 py-0.5 text-xs text-text-muted">{project.skillCount}</span>
        </button>
        {project.projectId !== 'global' && (
          <Button
            type="button"
            variant="ghost"
            size="icon"
            title={`打开 ${project.projectName} 项目目录`}
            aria-label={`打开项目目录 ${project.projectName}`}
            onClick={(event) => {
              event.stopPropagation()
              onOpenProject(project)
            }}
          >
            <FolderOpen className="h-4 w-4" />
          </Button>
        )}
      </div>
      {expanded && (
        <div className="space-y-1 px-3 py-2">
          {project.toolGroups.map((group) => (
            <ToolGroupNode
              key={group.groupId}
              group={group}
              expanded={expandedToolGroupIds.has(group.groupId)}
              expandedRootIds={expandedRootIds}
              selectedSkillId={selectedSkillId}
              groupByRoot={groupByRoot}
              onToggle={onToggleToolGroup}
              onToggleRoot={onToggleRoot}
              onSelectSkill={onSelectSkill}
              onRevealSkill={onRevealSkill}
              onOpenRoot={onOpenRoot}
              onChooseRoot={onChooseRoot}
            />
          ))}
        </div>
      )}
    </section>
  )
}