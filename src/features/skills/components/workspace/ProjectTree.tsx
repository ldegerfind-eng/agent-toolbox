import { AlertTriangle, FolderSearch } from 'lucide-react'
import type { ProjectSkill, ProjectToolGroup, ProjectWorkspace, ToolSkillRoot } from '../../types/workspace'
import { ProjectNode } from './ProjectNode'

interface ProjectTreeProps {
  projects: ProjectWorkspace[]
  globalGroups: ProjectToolGroup[]
  globalSkillCount: number
  expandedProjectIds: Set<string>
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

export function ProjectTree({
  projects,
  globalGroups,
  globalSkillCount,
  expandedProjectIds,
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
}: ProjectTreeProps) {
  const globalWorkspace: ProjectWorkspace | null = globalSkillCount > 0 ? {
    projectId: 'global',
    projectName: '全局 Skills',
    projectRoot: '',
    sourceType: 'manual-project',
    toolGroups: globalGroups,
    skillCount: globalSkillCount,
    scanErrors: [],
  } : null

  if (projects.length === 0 && !globalWorkspace) {
    return (
      <div className="flex min-h-72 flex-col items-center justify-center rounded-lg border border-dashed border-border px-6 text-center">
        <FolderSearch className="mb-3 h-8 w-8 text-text-muted" />
        <p className="font-medium text-text-primary">没有扫描到项目 Skill</p>
        <p className="mt-1 max-w-md text-sm leading-6 text-text-muted">添加项目集合目录或手动项目后重新扫描。适配器目录和未分类项目中的真实 `SKILL.md` 会显示在这里。</p>
      </div>
    )
  }

  return (
    <div className="space-y-3" aria-label="项目与 Skill 目录树">
      {projects.map((project) => (
        <ProjectNode
          key={project.projectId}
          project={project}
          expanded={expandedProjectIds.has(project.projectId)}
          expandedToolGroupIds={expandedToolGroupIds}
          expandedRootIds={expandedRootIds}
          selectedSkillId={selectedSkillId}
          groupByRoot={groupByRoot}
          onToggleProject={onToggleProject}
          onToggleToolGroup={onToggleToolGroup}
          onToggleRoot={onToggleRoot}
          onSelectSkill={onSelectSkill}
          onRevealSkill={onRevealSkill}
          onOpenProject={onOpenProject}
          onOpenRoot={onOpenRoot}
          onChooseRoot={onChooseRoot}
        />
      ))}
      {globalWorkspace && (
        <ProjectNode
          key="global"
          project={globalWorkspace}
          expanded={expandedProjectIds.has('global')}
          expandedToolGroupIds={expandedToolGroupIds}
          expandedRootIds={expandedRootIds}
          selectedSkillId={selectedSkillId}
          groupByRoot={groupByRoot}
          onToggleProject={onToggleProject}
          onToggleToolGroup={onToggleToolGroup}
          onToggleRoot={onToggleRoot}
          onSelectSkill={onSelectSkill}
          onRevealSkill={onRevealSkill}
          onOpenProject={() => undefined}
          onOpenRoot={onOpenRoot}
          onChooseRoot={onChooseRoot}
        />
      )}
    </div>
  )
}

export function ScanErrorPanel({ projects, globalErrors }: { projects: ProjectWorkspace[]; globalErrors: { path: string; message: string }[] }) {
  const errors = [...projects.flatMap((project) => project.scanErrors), ...globalErrors]
  if (errors.length === 0) return null

  return (
    <details className="rounded-lg border border-status-warning/30 bg-status-warning/10 p-3">
      <summary className="flex cursor-pointer items-center gap-2 text-sm font-medium text-status-warning">
        <AlertTriangle className="h-4 w-4" />
        扫描异常（{errors.length}）
      </summary>
      <ul className="mt-3 space-y-2 text-xs leading-5 text-text-secondary">
        {errors.map((error) => <li key={`${error.path}:${error.message}`}><span className="font-mono">{error.path}</span>：{error.message}</li>)}
      </ul>
    </details>
  )
}
