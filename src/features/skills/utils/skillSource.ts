import type { Skill } from '../types'

const CLIENT_LABELS: Record<string, string> = {
  '.cursor': 'Cursor',
  '.codex': 'Codex',
  '.agents': 'Agents',
  '.claude': 'Claude',
  '.wanlaicode': 'WanlaiCode',
  wanlaicode: 'WanlaiCode',
  opencode: 'OpenCode',
}

const PROJECT_CLIENT_SUFFIXES = ['.agents', '.claude', '.codex', '.cursor', '.wanlaicode', '.opencode']
const GLOBAL_CLIENT_CONTAINER_SEGMENTS = new Set(['.config', 'appdata', 'roaming'])

type SkillSourceInput = Pick<Skill, 'source_root'>
type SkillPathInput = Pick<Skill, 'id' | 'central_path' | 'source_root' | 'source_relative_path' | 'target_path'>

export function getSkillProjectGroup(skill: SkillSourceInput): string {
  return getScanRootGroup(skill.source_root) ?? '未归类项目'
}

export function getSkillProjectKey(skill: SkillSourceInput): string {
  return normalizePath(skill.source_root) || 'unassigned'
}

/**
 * Returns the physical Skill package directory. `central_path` is authoritative
 * for managed records; the recorded scan source keeps legacy records addressable.
 */
export function getSkillDirectoryPath(skill: SkillPathInput): string {
  if (skill.central_path.trim()) return skill.central_path

  const root = skill.source_root?.trim()
  const relative = skill.source_relative_path?.trim()
  if (root && relative) return `${root.replace(/[\\/]+$/, '')}/${relative}`

  return skill.target_path
}

export function getSkillDirectoryKey(skill: SkillPathInput): string {
  const path = normalizePath(getSkillDirectoryPath(skill))
  return path || `unresolved:${skill.id}`
}

/**
 * Keeps one current record per physical Skill directory without collapsing
 * equal names in different projects. The list API is newest-first, so the
 * first record wins when legacy duplicate rows are encountered.
 */
export function deduplicateSkills(skills: Skill[]): Skill[] {
  const unique = new Map<string, Skill>()
  for (const skill of skills) {
    const key = getSkillDirectoryKey(skill)
    if (!unique.has(key)) unique.set(key, skill)
  }
  return [...unique.values()]
}

function getScanRootGroup(sourceRoot: string | undefined): string | undefined {
  const parts = pathParts(sourceRoot)
  if (parts.length === 0) return

  const clientLabel = getGlobalClientLabel(parts)
  if (clientLabel) return clientLabel

  const rootName = parts.at(-1)
  if (!rootName || isDriveRoot(rootName)) return
  return stripProjectClientSuffix(rootName)
}

function stripProjectClientSuffix(name: string) {
  const suffix = PROJECT_CLIENT_SUFFIXES.find((value) => name.toLowerCase().endsWith(value))
  return suffix ? name.slice(0, -suffix.length) || name : name
}

function getGlobalClientLabel(parts: string[]): string | undefined {
  const lower = parts.map((part) => part.toLowerCase())

  for (let clientIndex = lower.length - 1; clientIndex >= 0; clientIndex -= 1) {
    const label = CLIENT_LABELS[lower[clientIndex]]
    if (!label) continue

    const homeIndex = Math.max(lower.lastIndexOf('users'), lower.lastIndexOf('home'))
    if (homeIndex < 0 || clientIndex <= homeIndex + 1) continue
    if (lower.slice(homeIndex + 2, clientIndex).every((part) => GLOBAL_CLIENT_CONTAINER_SEGMENTS.has(part))) {
      return label
    }
  }
}

function pathParts(path: string | undefined) {
  return normalizeDisplayPath(path)
    .split('/')
    .map((part) => part.trim())
    .filter(Boolean)
}

function normalizePath(path: string | undefined) {
  return normalizeDisplayPath(path).toLowerCase()
}

function normalizeDisplayPath(path: string | undefined) {
  const input = path?.trim()
  if (!input) return ''

  let normalized = input.replace(/\\/g, '/')
  if (/^\/\/\?\/unc\//i.test(normalized)) normalized = `//${normalized.slice(8)}`
  else normalized = normalized.replace(/^\/\/\?\//, '')

  const drive = normalized.match(/^([a-z]:)(?:\/|$)/i)?.[1]
  const isUnc = normalized.startsWith('//')
  const parts = (drive ? normalized.slice(drive.length) : normalized)
    .split('/')
    .filter(Boolean)
    .reduce<string[]>((resolved, part) => {
      if (part === '.') return resolved
      if (part === '..') {
        const minimumLength = isUnc ? 2 : 0
        if (resolved.length > minimumLength) resolved.pop()
        return resolved
      }
      resolved.push(part)
      return resolved
    }, [])

  if (drive) return `${drive}/${parts.join('/')}`.replace(/\/$/, '')
  if (isUnc) return `//${parts.join('/')}`
  return parts.join('/')
}

function isDriveRoot(segment: string) {
  return /^[a-z]:$/i.test(segment)
}
