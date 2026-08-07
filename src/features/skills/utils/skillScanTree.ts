import type { SkillScanCandidate } from '../types'

export interface SkillScanTreeNode {
  id: string
  name: string
  path: string
  candidate?: SkillScanCandidate
  children: SkillScanTreeNode[]
}

interface MutableSkillScanTreeNode {
  id: string
  name: string
  path: string
  candidate?: SkillScanCandidate
  children: Map<string, MutableSkillScanTreeNode>
}

export function buildSkillScanTree(candidates: SkillScanCandidate[]): SkillScanTreeNode[] {
  const roots = new Map<string, MutableSkillScanTreeNode>()

  for (const candidate of candidates) {
    const sourceRoot = candidate.source_root || candidate.absolute_path
    const rootId = normalizePath(sourceRoot).toLowerCase()
    const root = roots.get(rootId) ?? {
      id: `root:${rootId}`,
      name: sourceRoot,
      path: sourceRoot,
      children: new Map(),
    }
    roots.set(rootId, root)

    let current = root
    for (const segment of candidatePathSegments(candidate)) {
      const childPath = joinDisplayPath(current.path, segment)
      const childId = `${current.id}/${segment}`
      const child = current.children.get(segment) ?? {
        id: childId,
        name: segment,
        path: childPath,
        children: new Map(),
      }
      current.children.set(segment, child)
      current = child
    }
    current.candidate = candidate
  }

  return Array.from(roots.values())
    .map(finalizeTreeNode)
    .sort((left, right) => left.name.localeCompare(right.name))
}

function candidatePathSegments(candidate: SkillScanCandidate) {
  const relativePath = normalizePath(candidate.source_relative_path)
  if (relativePath) return relativePath.split('/').filter(Boolean)

  const absolutePath = normalizePath(candidate.absolute_path)
  const sourceRoot = normalizePath(candidate.source_root)
  const remainder = sourceRoot && absolutePath.startsWith(`${sourceRoot}/`)
    ? absolutePath.slice(sourceRoot.length + 1)
    : absolutePath
  return remainder.split('/').filter(Boolean)
}

function normalizePath(path: string) {
  return path.trim().replace(/\\/g, '/').replace(/^\/+|\/+$/g, '')
}

function joinDisplayPath(parent: string, name: string) {
  const separator = parent.includes('\\') ? '\\' : '/'
  return `${parent.replace(/[\\/]$/, '')}${separator}${name}`
}

function finalizeTreeNode(node: MutableSkillScanTreeNode): SkillScanTreeNode {
  return {
    id: node.id,
    name: node.name,
    path: node.path,
    candidate: node.candidate,
    children: Array.from(node.children.values())
      .map(finalizeTreeNode)
      .sort((left, right) => left.name.localeCompare(right.name)),
  }
}
