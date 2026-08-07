import { ChevronDown, FolderOpen, MoreHorizontal } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { cn } from '@/lib/utils'
import type { ProjectSkill, ProjectToolGroup, ToolSkillRoot } from '../../types/workspace'
import { SkillNode } from './SkillNode'

interface ToolGroupNodeProps {
  group: ProjectToolGroup
  expanded: boolean
  expandedRootIds: Set<string>
  selectedSkillId?: string
  groupByRoot: boolean
  onToggle: (groupId: string) => void
  onToggleRoot: (rootId: string) => void
  onSelectSkill: (skill: ProjectSkill) => void
  onRevealSkill: (skill: ProjectSkill) => void
  onOpenRoot: (root: ToolSkillRoot) => void
  onChooseRoot: (group: ProjectToolGroup) => void
}

export function ToolGroupNode({
  group,
  expanded,
  expandedRootIds,
  selectedSkillId,
  groupByRoot,
  onToggle,
  onToggleRoot,
  onSelectSkill,
  onRevealSkill,
  onOpenRoot,
  onChooseRoot,
}: ToolGroupNodeProps) {
  const multipleRoots = group.roots.length > 1
  const compatibleTools = group.compatibleToolKeys.join('、')

  return (
    <section className="border-l border-border pl-3">
      <div className="flex items-center gap-1 rounded-md pr-1 hover:bg-bg-hover">
        <button
          type="button"
          className="flex min-w-0 flex-1 cursor-pointer items-center gap-2 px-2 py-2 text-left transition-colors duration-200 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-brand-primary"
          aria-label={`${expanded ? '收起' : '展开'}工具 ${group.toolName}`}
          aria-expanded={expanded}
          onClick={() => onToggle(group.groupId)}
        >
          <ChevronDown className={cn('h-4 w-4 shrink-0 transition-transform duration-200', !expanded && '-rotate-90')} />
          <span className="min-w-0 flex-1 truncate text-sm font-medium text-text-primary">{group.toolName}</span>
          <span className="rounded bg-bg-base px-2 py-0.5 text-xs text-text-muted">{group.skillCount}</span>
        </button>
        {multipleRoots ? (
          <Button
            type="button"
            variant="ghost"
            size="icon"
            title="选择要打开的来源目录"
            aria-label={`选择 ${group.toolName} 的来源目录`}
            onClick={(event) => {
              event.stopPropagation()
              onChooseRoot(group)
            }}
          >
            <MoreHorizontal className="h-4 w-4" />
          </Button>
        ) : group.roots[0] ? (
          <Button
            type="button"
            variant="ghost"
            size="icon"
            title={`打开 ${group.toolName} 目录`}
            aria-label={`打开 ${group.toolName} 目录`}
            onClick={(event) => {
              event.stopPropagation()
              onOpenRoot(group.roots[0])
            }}
          >
            <FolderOpen className="h-4 w-4" />
          </Button>
        ) : null}
      </div>
      {expanded && (
        <div className="space-y-1 py-1 pl-3">
          {group.sharedDirectory && compatibleTools && (
            <p className="px-3 pb-1 text-xs text-text-muted">兼容工具：{compatibleTools}</p>
          )}
          {groupByRoot && multipleRoots
            ? group.roots.map((root) => (
              <ToolRootNode
                key={root.rootId}
                root={root}
                skills={group.skills.filter((skill) => skill.rootId === root.rootId)}
                expanded={expandedRootIds.has(root.rootId)}
                selectedSkillId={selectedSkillId}
                onToggle={onToggleRoot}
                onSelectSkill={onSelectSkill}
                onRevealSkill={onRevealSkill}
                onOpenRoot={onOpenRoot}
              />
            ))
            : group.skills.map((skill) => (
              <SkillNode
                key={skill.skillId}
                skill={skill}
                selected={skill.skillId === selectedSkillId}
                showRoot={multipleRoots}
                onSelect={onSelectSkill}
                onReveal={onRevealSkill}
              />
            ))}
        </div>
      )}
    </section>
  )
}

interface ToolRootNodeProps {
  root: ToolSkillRoot
  skills: ProjectSkill[]
  expanded: boolean
  selectedSkillId?: string
  onToggle: (rootId: string) => void
  onSelectSkill: (skill: ProjectSkill) => void
  onRevealSkill: (skill: ProjectSkill) => void
  onOpenRoot: (root: ToolSkillRoot) => void
}

export function ToolRootNode({ root, skills, expanded, selectedSkillId, onToggle, onSelectSkill, onRevealSkill, onOpenRoot }: ToolRootNodeProps) {
  return (
    <div className="border-l border-border pl-3">
      <div className="flex items-center gap-1 rounded-md hover:bg-bg-hover">
        <button
          type="button"
          className="flex min-w-0 flex-1 cursor-pointer items-center gap-2 px-2 py-1.5 text-left text-sm focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-brand-primary"
          aria-label={`${expanded ? '收起' : '展开'}来源 ${root.relativeSkillsRoot}`}
          aria-expanded={expanded}
          onClick={() => onToggle(root.rootId)}
        >
          <ChevronDown className={cn('h-3.5 w-3.5 transition-transform', !expanded && '-rotate-90')} />
          <span className="min-w-0 flex-1 truncate font-mono text-xs text-text-secondary">{root.relativeSkillsRoot}</span>
          <span className="text-xs text-text-muted">{skills.length}</span>
        </button>
        <Button
          type="button"
          variant="ghost"
          size="icon"
          title={`打开 ${root.relativeSkillsRoot}`}
          aria-label={`打开来源目录 ${root.relativeSkillsRoot}`}
          onClick={(event) => {
            event.stopPropagation()
            onOpenRoot(root)
          }}
        >
          <FolderOpen className="h-3.5 w-3.5" />
        </Button>
      </div>
      {expanded && skills.map((skill) => (
        <SkillNode
          key={skill.skillId}
          skill={skill}
          selected={skill.skillId === selectedSkillId}
          showRoot={false}
          onSelect={onSelectSkill}
          onReveal={onRevealSkill}
        />
      ))}
    </div>
  )
}