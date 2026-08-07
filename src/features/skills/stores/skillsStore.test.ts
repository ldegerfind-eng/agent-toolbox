import { afterEach, describe, expect, it, vi } from 'vitest'
import type { Skill } from '../types'

const { getSkillListMock } = vi.hoisted(() => ({
  getSkillListMock: vi.fn(),
}))

vi.mock('../services/skillsApi', () => ({
  getSkillList: getSkillListMock,
}))

import { useSkillsStore } from './skillsStore'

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

afterEach(() => {
  vi.clearAllMocks()
  useSkillsStore.setState({ skills: [], loading: false, error: null })
})

describe('skillsStore', () => {
  it('replaces old scan state instead of appending it to a later scan result', async () => {
    const stale = makeSkill({ id: 'stale', central_path: 'D:\\Projects\\project-a\\deleted-skill' })
    const current = makeSkill({ id: 'current', central_path: 'D:\\Projects\\project-a\\current-skill' })
    getSkillListMock
      .mockResolvedValueOnce([stale])
      .mockResolvedValueOnce([current])

    await useSkillsStore.getState().loadSkills()
    await useSkillsStore.getState().loadSkills()

    expect(useSkillsStore.getState().skills).toEqual([current])
  })

  it('keeps one state record for path variants of the same Skill directory', () => {
    const cached = makeSkill({
      id: 'cached',
      central_path: 'd:/projects/project-a/skills/review/',
    })
    const scanned = makeSkill({
      id: 'scanned',
      central_path: 'D:\\Projects\\project-a\\skills\\review',
    })

    useSkillsStore.getState().addSkill(cached)
    useSkillsStore.getState().addSkill(scanned)

    expect(useSkillsStore.getState().skills).toEqual([scanned])
  })

  it('preserves same-named Skills in different physical directories', () => {
    const first = makeSkill({
      id: 'first',
      name: 'writing',
      central_path: 'D:\\Projects\\project-a\\writing',
    })
    const second = makeSkill({
      id: 'second',
      name: 'writing',
      central_path: 'E:\\Projects\\project-b\\writing',
    })

    useSkillsStore.getState().addSkill(first)
    useSkillsStore.getState().addSkill(second)

    expect(useSkillsStore.getState().skills).toEqual([second, first])
  })
})