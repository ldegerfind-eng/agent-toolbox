import { useState } from 'react'
import { AlertTriangle, FolderSearch } from 'lucide-react'
import { Button } from '@/components/ui/button'
import type { ProjectSkill, ProjectToolGroup, ProjectWorkspace, ToolSkillRoot, WorkspaceSkillPackageListing } from '../../types/workspace'
import type { ExplorerDirectoryNode } from '../../utils/workspaceExplorerTree'
import { ProjectNode } from './ProjectNode'

interface ProjectTreeProps {
  projects: ProjectWorkspace[]
  globalGroups: ProjectToolGroup[]
  globalSkillCount: number
  expandedProjectIds: Set<string>
  expandedRootIds: Set<string>
  selectedSkillId?: string
  selectedFilePath?: string
  selectedDirectoryId?: string
  packageListings: Record<string, WorkspaceSkillPackageListing | undefined>
  loadingPackageIds: Set<string>
  onToggleProject: (projectId: string) => void
  onToggleRoot: (rootId: string) => void
  onToggleSkill: (skill: ProjectSkill) => void
  onSelectDirectory: (directory: ExplorerDirectoryNode) => void
  onSelectSkill: (skill: ProjectSkill) => void
  onSelectSkillFile: (skill: ProjectSkill, path: string) => void
  onRevealSkill: (skill: ProjectSkill) => void
  onOpenProject: (project: ProjectWorkspace) => void
  onOpenRoot: (root: ToolSkillRoot) => void
}

export function ProjectTree({
  projects,
  globalGroups,
  globalSkillCount,
  expandedProjectIds,
  expandedRootIds,
  selectedSkillId,
  selectedFilePath,
  selectedDirectoryId,
  packageListings,
  loadingPackageIds,
  onToggleProject,
  onToggleRoot,
  onToggleSkill,
  onSelectDirectory,
  onSelectSkill,
  onSelectSkillFile,
  onRevealSkill,
  onOpenProject,
  onOpenRoot,
}: ProjectTreeProps) {
  const [showEmptyProjects, setShowEmptyProjects] = useState(false)
  const globalWorkspace: ProjectWorkspace | null = globalSkillCount > 0 ? {
    projectId: 'global',
    projectName: '全局 Skills',
    projectRoot: '',
    sourceType: 'manual-project',
    toolGroups: globalGroups,
    skillCount: globalSkillCount,
    scanErrors: [],
  } : null
  const emptyProjectCount = projects.filter((project) => project.skillCount === 0 && project.scanErrors.length === 0).length
  const visibleProjects = showEmptyProjects
    ? projects
    : projects.filter((project) => project.skillCount > 0 || project.scanErrors.length > 0)

  if (projects.length === 0 && !globalWorkspace) {
    return (
      <div className="flex min-h-72 flex-col items-center justify-center rounded-lg border border-dashed border-border px-6 text-center">
        <FolderSearch className="mb-3 h-8 w-8 text-text-muted" />
        <p className="font-medium text-text-primary">没有扫描到项目 Skill</p>
        <p className="mt-1 max-w-md text-sm leading-6 text-text-muted">添加项目集合目录或手动项目后重新扫描，包含 `SKILL.md` 的目录会按真实路径显示。</p>
      </div>
    )
  }

  return (
    <div className="space-y-1" aria-label="项目与 Skill 目录树">
      {emptyProjectCount > 0 && (
        <div className="flex justify-end pb-1">
          <Button type="button" variant="ghost" size="sm" onClick={() => setShowEmptyProjects((current) => !current)}>
            {showEmptyProjects ? '隐藏空项目' : `显示空项目（${emptyProjectCount}）`}
          </Button>
        </div>
      )}
      {visibleProjects.map((project) => (
        <ProjectNode
          key={project.projectId}
          project={project}
          expanded={expandedProjectIds.has(project.projectId)}
          expandedRootIds={expandedRootIds}
          selectedSkillId={selectedSkillId}
          selectedFilePath={selectedFilePath}
          selectedDirectoryId={selectedDirectoryId}
          packageListings={packageListings}
          loadingPackageIds={loadingPackageIds}
          onToggleProject={onToggleProject}
          onToggleRoot={onToggleRoot}
          onToggleSkill={onToggleSkill}
          onSelectDirectory={onSelectDirectory}
          onSelectSkill={onSelectSkill}
          onSelectSkillFile={onSelectSkillFile}
          onRevealSkill={onRevealSkill}
          onOpenProject={onOpenProject}
          onOpenRoot={onOpenRoot}
        />
      ))}
      {globalWorkspace && (
        <ProjectNode
          key="global"
          project={globalWorkspace}
          expanded={expandedProjectIds.has('global')}
          expandedRootIds={expandedRootIds}
          selectedSkillId={selectedSkillId}
          selectedFilePath={selectedFilePath}
          selectedDirectoryId={selectedDirectoryId}
          packageListings={packageListings}
          loadingPackageIds={loadingPackageIds}
          onToggleProject={onToggleProject}
          onToggleRoot={onToggleRoot}
          onToggleSkill={onToggleSkill}
          onSelectDirectory={onSelectDirectory}
          onSelectSkill={onSelectSkill}
          onSelectSkillFile={onSelectSkillFile}
          onRevealSkill={onRevealSkill}
          onOpenProject={() => undefined}
          onOpenRoot={onOpenRoot}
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
