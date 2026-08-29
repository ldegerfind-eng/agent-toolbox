import { ChevronRight, Folder, FolderOpen } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { cn } from '@/lib/utils'
import type { ProjectSkill, ProjectWorkspace, ToolSkillRoot, WorkspaceSkillPackageListing } from '../../types/workspace'
import { buildGlobalExplorerTree, buildProjectExplorerTree, skillExpansionId, type ExplorerDirectoryNode } from '../../utils/workspaceExplorerTree'
import { SkillNode, SkillPackageContents } from './SkillNode'

interface ProjectNodeProps {
  project: ProjectWorkspace
  expanded: boolean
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

export function ProjectNode({
  project,
  expanded,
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
}: ProjectNodeProps) {
  const tree = project.projectId === 'global'
    ? buildGlobalExplorerTree(project.toolGroups)
    : buildProjectExplorerTree(project)

  return (
    <section>
      <div className="flex items-center gap-1 rounded-md hover:bg-bg-hover">
        <button
          type="button"
          className="flex min-w-0 flex-1 cursor-pointer items-center gap-2 px-2 py-1.5 text-left transition-colors duration-200 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-brand-primary"
          aria-label={`${expanded ? '收起' : '展开'}项目 ${project.projectName}`}
          aria-expanded={expanded}
          onClick={() => onToggleProject(project.projectId)}
        >
          <ChevronRight className={cn('h-4 w-4 shrink-0 transition-transform duration-200', expanded && 'rotate-90')} />
          {expanded ? <FolderOpen className="h-4 w-4 shrink-0 text-brand-primary" /> : <Folder className="h-4 w-4 shrink-0 text-brand-primary" />}
          <span className="min-w-0 flex-1 truncate font-medium text-text-primary">{project.projectName}</span>
          <span className="rounded-full bg-bg-hover px-2 py-0.5 text-xs tabular-nums text-text-muted" aria-label={`${project.projectName} 包含 ${project.skillCount} 个 Skill`}>{project.skillCount}</span>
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
        <div className="ml-4 border-l border-border pl-2">
          {tree.directories.map((directory) => <DirectoryNode key={directory.id} directory={directory} expandedRootIds={expandedRootIds} selectedSkillId={selectedSkillId} selectedFilePath={selectedFilePath} selectedDirectoryId={selectedDirectoryId} packageListings={packageListings} loadingPackageIds={loadingPackageIds} onToggle={onToggleRoot} onToggleSkill={onToggleSkill} onSelectDirectory={onSelectDirectory} onSelectSkill={onSelectSkill} onSelectSkillFile={onSelectSkillFile} onRevealSkill={onRevealSkill} onOpenRoot={onOpenRoot} />)}
          {tree.rootSkills.map((skill) => <SkillNode key={skill.skillId} skill={skill} selected={skill.skillId === selectedSkillId} selectedFilePath={skill.skillId === selectedSkillId ? selectedFilePath : undefined} expanded={expandedRootIds.has(skillExpansionId(skill))} onToggle={onToggleSkill} onSelect={onSelectSkill} onSelectFile={onSelectSkillFile} onReveal={onRevealSkill} listing={packageListings[skill.skillId]} loadingPackage={loadingPackageIds.has(skill.skillId)} />)}
          {tree.directSkills.map((skill) => <SkillPackageContents key={skill.skillId} skill={skill} listing={packageListings[skill.skillId]} loading={loadingPackageIds.has(skill.skillId)} selectedFilePath={skill.skillId === selectedSkillId ? selectedFilePath : undefined} onSelectFile={onSelectSkillFile} />)}
        </div>
      )}
    </section>
  )
}

function DirectoryNode({ directory, expandedRootIds, selectedSkillId, selectedFilePath, selectedDirectoryId, packageListings, loadingPackageIds, onToggle, onToggleSkill, onSelectDirectory, onSelectSkill, onSelectSkillFile, onRevealSkill, onOpenRoot }: {
  directory: ExplorerDirectoryNode
  expandedRootIds: Set<string>
  selectedSkillId?: string
  selectedFilePath?: string
  selectedDirectoryId?: string
  packageListings: Record<string, WorkspaceSkillPackageListing | undefined>
  loadingPackageIds: Set<string>
  onToggle: (id: string) => void
  onToggleSkill: (skill: ProjectSkill) => void
  onSelectDirectory: (directory: ExplorerDirectoryNode) => void
  onSelectSkill: (skill: ProjectSkill) => void
  onSelectSkillFile: (skill: ProjectSkill, path: string) => void
  onRevealSkill: (skill: ProjectSkill) => void
  onOpenRoot: (root: ToolSkillRoot) => void
}) {
  const expanded = expandedRootIds.has(directory.id)
  const selected = selectedDirectoryId === directory.id
  return <div>
    <div className={cn('flex items-center gap-1 rounded-md hover:bg-bg-hover', selected && 'bg-brand-primary/10 text-brand-primary')}>
      <button type="button" className="flex min-w-0 flex-1 cursor-pointer items-center gap-2 px-2 py-1.5 text-left focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-brand-primary" aria-label={`${expanded ? '收起' : '展开'}目录 ${directory.name}`} aria-expanded={expanded} aria-pressed={selected} onClick={() => { onSelectDirectory(directory); onToggle(directory.id) }}>
        <ChevronRight className={cn('h-3.5 w-3.5 shrink-0 transition-transform', expanded && 'rotate-90')} />
        {expanded ? <FolderOpen className="h-4 w-4 shrink-0 text-status-warning" /> : <Folder className="h-4 w-4 shrink-0 text-status-warning" />}
        <span className="min-w-0 flex-1 truncate font-mono text-sm text-text-secondary">{directory.name}</span>
        <span className="rounded-full bg-bg-hover px-2 py-0.5 text-xs tabular-nums text-text-muted" aria-label={`${directory.name} 包含 ${directory.skillCount} 个 Skill`}>{directory.skillCount}</span>
      </button>
      {directory.root && <Button type="button" variant="ghost" size="icon" aria-label={`打开目录 ${directory.path}`} title={`打开 ${directory.path}`} onClick={() => onOpenRoot(directory.root!)}><FolderOpen className="h-4 w-4" /></Button>}
    </div>
    {expanded && <div className="ml-4 border-l border-border pl-2">
      {directory.directories.map((child) => <DirectoryNode key={child.id} directory={child} expandedRootIds={expandedRootIds} selectedSkillId={selectedSkillId} selectedFilePath={selectedFilePath} selectedDirectoryId={selectedDirectoryId} packageListings={packageListings} loadingPackageIds={loadingPackageIds} onToggle={onToggle} onToggleSkill={onToggleSkill} onSelectDirectory={onSelectDirectory} onSelectSkill={onSelectSkill} onSelectSkillFile={onSelectSkillFile} onRevealSkill={onRevealSkill} onOpenRoot={onOpenRoot} />)}
      {directory.skills.map((skill) => <SkillNode key={skill.skillId} skill={skill} selected={skill.skillId === selectedSkillId} selectedFilePath={skill.skillId === selectedSkillId ? selectedFilePath : undefined} expanded={expandedRootIds.has(skillExpansionId(skill))} onToggle={onToggleSkill} onSelect={onSelectSkill} onSelectFile={onSelectSkillFile} onReveal={onRevealSkill} listing={packageListings[skill.skillId]} loadingPackage={loadingPackageIds.has(skill.skillId)} />)}
    </div>}
  </div>
}
