import { describe, expect, it } from 'vitest'
import type { Skill } from '../types'
import { deduplicateSkills, getSkillDirectoryKey, getSkillProjectGroup, getSkillProjectKey } from './skillSource'

function getGroup(sourceRoot: string | undefined) {
  return getSkillProjectGroup({ source_root: sourceRoot })
}

function makeSkill(overrides: Partial<Skill> = {}): Skill {
  return {
    id: 'skill-1',
    name: 'review',
    source_type: 'central',
    central_path: 'D:\\Skills\\review',
    source_health: 'ok',
    status: 'ok',
    target_path: 'D:\\Skills\\review',
    tags: [],
    sort_index: 0,
    independent_copy: false,
    created_at: '2026-08-01T00:00:00Z',
    updated_at: '2026-08-01T00:00:00Z',
    ...overrides,
  }
}

describe('getSkillProjectGroup', () => {
  it('uses the saved scan root name for every Skill below that root', () => {
    const sourceRoot = 'D:\\ai-coding'

    expect(getGroup(sourceRoot)).toBe('ai-coding')
  })

  it('uses the project directory name for a project-specific client directory', () => {
    expect(getGroup('D:\\Projects\\项目A')).toBe('项目A')
    expect(getGroup('D:\\Projects\\项目A.agents')).toBe('项目A')
    expect(getGroup('D:\\Projects\\项目A.opencode')).toBe('项目A')
  })

  it('keeps same-named projects on different drives separate', () => {
    expect(getSkillProjectKey({ source_root: 'C:\\Projects\\项目A' }))
      .not.toBe(getSkillProjectKey({ source_root: 'D:\\Projects\\项目A' }))
  })

  it.each([
    ['Cursor', 'C:\\Users\\asus\\.cursor\\skills'],
    ['Codex', 'C:\\Users\\asus\\.codex\\skills'],
    ['Agents', 'C:\\Users\\asus\\.agents\\skills'],
    ['Claude', 'C:\\Users\\asus\\.claude\\skills'],
    ['WanlaiCode', 'C:\\Users\\asus\\AppData\\Roaming\\WanlaiCode\\skills'],
    ['OpenCode', 'C:\\Users\\asus\\.config\\opencode\\skills'],
  ] as const)('keeps the global %s scan root under its client label', (expected, sourceRoot) => {
    expect(getGroup(sourceRoot)).toBe(expected)
  })

  it('uses the uncategorized project group when no scan root was saved', () => {
    expect(getGroup(undefined)).toBe('未归类项目')
  })
})

describe('deduplicateSkills', () => {
  it('collapses seven cached representations of five physical Skill directories', () => {
    const projectRoot = 'D:\\demo\\ai-coding\\paiban-Skills'
    const base = `${projectRoot}\\`
    const skills = [
      makeSkill({ id: '01-current', name: '01-doocs-md', central_path: `${base}01-doocs-md`, source_root: projectRoot, source_relative_path: '01-doocs-md' }),
      makeSkill({ id: '01-legacy', name: '01-doocs-md', central_path: 'd:/demo/ai-coding/paiban-skills/01-doocs-md/', source_root: projectRoot, source_relative_path: '01-doocs-md' }),
      makeSkill({ id: '02', name: '02-gzh-design-skill', central_path: `${base}02-gzh-design-skill`, source_root: projectRoot, source_relative_path: '02-gzh-design-skill' }),
      makeSkill({ id: '03-current', name: '03-md2wechat-skill', central_path: `${base}03-md2wechat-skill`, source_root: projectRoot, source_relative_path: '03-md2wechat-skill' }),
      makeSkill({ id: '03-legacy', name: '03-md2wechat-skill', central_path: '', target_path: '', source_root: `${projectRoot}\\.`, source_relative_path: '03-md2wechat-skill' }),
      makeSkill({ id: '04', name: '04-markdown-nice', central_path: `${base}04-markdown-nice`, source_root: projectRoot, source_relative_path: '04-markdown-nice' }),
      makeSkill({ id: '05', name: '05-wewrite', central_path: `${base}05-wewrite`, source_root: projectRoot, source_relative_path: '05-wewrite' }),
    ]

    const visibleSkills = deduplicateSkills(skills)

    expect(visibleSkills).toHaveLength(5)
    expect(visibleSkills.map((skill) => skill.name)).toEqual([
      '01-doocs-md',
      '02-gzh-design-skill',
      '03-md2wechat-skill',
      '04-markdown-nice',
      '05-wewrite',
    ])
  })

  it('normalizes case, separators, trailing slashes, dot segments, and verbatim prefixes', () => {
    const canonical = makeSkill({ central_path: 'D:\\Projects\\demo\\skills\\review' })
    const legacy = makeSkill({
      id: 'legacy',
      central_path: '\\\\?\\D:\\PROJECTS\\demo\\skills\\.\\review\\',
    })

    expect(getSkillDirectoryKey(legacy)).toBe(getSkillDirectoryKey(canonical))
  })

  it('keeps same-named Skills that use different physical directories', () => {
    const skills = deduplicateSkills([
      makeSkill({ id: 'project-a', name: 'writing', central_path: 'D:\\Projects\\project-a\\writing' }),
      makeSkill({ id: 'project-b', name: 'writing', central_path: 'E:\\Projects\\project-b\\writing' }),
    ])

    expect(skills).toHaveLength(2)
  })
})
