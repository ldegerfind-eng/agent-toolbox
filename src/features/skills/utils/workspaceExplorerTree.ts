import type { ProjectSkill, ProjectToolGroup, ProjectWorkspace, ToolSkillRoot } from '../types/workspace'

export interface ExplorerDirectoryNode {
  id: string
  name: string
  path: string
  root?: ToolSkillRoot
  directories: ExplorerDirectoryNode[]
  skills: ProjectSkill[]
  skillCount: number
}

export interface WorkspaceExplorerTree {
  directories: ExplorerDirectoryNode[]
  rootSkills: ProjectSkill[]
  directSkills: ProjectSkill[]
}

interface MutableDirectoryNode extends Omit<ExplorerDirectoryNode, 'directories' | 'skillCount'> {
  directories: Map<string, MutableDirectoryNode>
}

export function buildProjectExplorerTree(project: ProjectWorkspace): WorkspaceExplorerTree {
  return buildTree(project.projectId, project.toolGroups, false)
}

export function buildGlobalExplorerTree(groups: ProjectToolGroup[]): WorkspaceExplorerTree {
  return buildTree('global', groups, true)
}

export function collectExplorerDirectoryIds(projects: ProjectWorkspace[], globalGroups: ProjectToolGroup[]) {
  const roots = [
    ...projects.flatMap((project) => buildProjectExplorerTree(project).directories),
    ...buildGlobalExplorerTree(globalGroups).directories,
  ]
  const ids: string[] = []
  const visit = (node: ExplorerDirectoryNode) => {
    ids.push(node.id)
    node.directories.forEach(visit)
  }
  roots.forEach(visit)
  return ids
}

export function skillExpansionId(skill: ProjectSkill) {
  return `skill:${skill.skillId}`
}

function buildTree(projectId: string, groups: ProjectToolGroup[], global: boolean) {
  const roots = new Map<string, MutableDirectoryNode>()
  const rootSkills: ProjectSkill[] = []
  const directSkills: ProjectSkill[] = []
  const physicalRoots = groups.flatMap((group) => group.roots)

  for (const skill of groups.flatMap((group) => group.skills)) {
    const root = physicalRoots.find((candidate) => candidate.rootId === skill.rootId)
    const skillSegments = pathSegments(global ? skill.relativeToSkillsRoot : skill.relativeToProject)
    if (!global && skillSegments.length === 0) {
      directSkills.push(skill)
      continue
    }
    const segments = global
      ? [root?.skillsRoot || skill.skillsRoot, ...skillSegments.slice(0, -1)]
      : skillSegments.slice(0, -1)

    if (segments.length === 0) {
      rootSkills.push(skill)
      continue
    }
    let level = roots
    let accumulated = ''

    for (const segment of segments) {
      accumulated = accumulated ? `${accumulated}/${segment}` : segment
      const id = `${projectId}:${normalizePath(accumulated)}`
      let directory = level.get(segment)
      if (!directory) {
        directory = {
          id,
          name: segment,
          path: global ? accumulated : joinPath(skill.projectRoot, accumulated),
          directories: new Map(),
          skills: [],
        }
        level.set(segment, directory)
      }
      if (root && (global ? segment === segments[0] : normalizePath(accumulated) === normalizePath(root.relativeSkillsRoot))) {
        directory.root = root
      }
      level = directory.directories
    }

    const leaf = findDirectory(roots, segments)
    leaf?.skills.push(skill)
  }

  return {
    directories: Array.from(roots.values())
      .map(finalize)
      .sort((left, right) => left.name.localeCompare(right.name)),
    rootSkills: sortSkills(rootSkills),
    directSkills: sortSkills(directSkills),
  }
}

function findDirectory(roots: Map<string, MutableDirectoryNode>, segments: string[]) {
  let level = roots
  let current: MutableDirectoryNode | undefined
  for (const segment of segments) {
    current = level.get(segment)
    if (!current) return undefined
    level = current.directories
  }
  return current
}

function finalize(node: MutableDirectoryNode): ExplorerDirectoryNode {
  const directories = Array.from(node.directories.values())
    .map(finalize)
    .sort((left, right) => left.name.localeCompare(right.name))
  const skills = sortSkills(node.skills)
  return {
    ...node,
    directories,
    skills,
    skillCount: skills.length + directories.reduce((total, directory) => total + directory.skillCount, 0),
  }
}

function sortSkills(skills: ProjectSkill[]) {
  return [...skills].sort((left, right) => left.skillFolderName.localeCompare(right.skillFolderName))
}

function pathSegments(path: string) {
  return normalizePath(path).split('/').filter(Boolean)
}

function normalizePath(path: string) {
  return path.trim().replaceAll('\\', '/').replace(/^\/+|\/+$/g, '')
}

function joinPath(root: string, relative: string) {
  const separator = root.includes('\\') ? '\\' : '/'
  return `${root.replace(/[\\/]$/, '')}${separator}${relative.replaceAll('/', separator)}`
}
