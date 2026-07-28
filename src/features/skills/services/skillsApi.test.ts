import { beforeEach, describe, expect, it, vi } from 'vitest'

const { invokeMock } = vi.hoisted(() => ({
  invokeMock: vi.fn(),
}))

vi.mock('@tauri-apps/api/core', () => ({
  invoke: invokeMock,
}))

import { adoptScannedSkills, checkSkillHealth, getSkillTargetRoots, inspectSkillPath, scanSkillInventory } from './skillsApi'

describe('skills scan service contract', () => {
  beforeEach(() => {
    invokeMock.mockReset()
  })

  it('passes the selected project roots to the scan command', async () => {
    invokeMock.mockResolvedValue({ candidates: [], warnings: [], roots: [], scanned_directories: 0, complete: true })

    await scanSkillInventory('scan-1', { mode: 'selectedRoots', roots: ['D:\\work\\project'] })

    expect(invokeMock).toHaveBeenCalledWith('scan_skill_inventory', {
      scanId: 'scan-1',
      scope: { mode: 'selectedRoots', roots: ['D:\\work\\project'] },
    })
  })

  it('keeps the same scan scope when adopting selected candidates', async () => {
    invokeMock.mockResolvedValue([])

    await adoptScannedSkills(
      ['D:\\work\\demo\\.agents\\skills\\review'],
      { mode: 'allProjects', roots: [] },
      ['D:\\work\\demo\\.agents\\skills\\review'],
    )

    expect(invokeMock).toHaveBeenCalledWith('adopt_scanned_skills', {
      paths: ['D:\\work\\demo\\.agents\\skills\\review'],
      scope: { mode: 'allProjects', roots: [] },
      independentPaths: ['D:\\work\\demo\\.agents\\skills\\review'],
    })
  })

  it('passes a dropped Skill path to the inspection command', async () => {
    invokeMock.mockResolvedValue({ name: 'review-pack' })

    await inspectSkillPath('D:\\skills\\review-pack\\SKILL.md')

    expect(invokeMock).toHaveBeenCalledWith('inspect_skill_path', {
      path: 'D:\\skills\\review-pack\\SKILL.md',
    })
  })

  it('loads target roots and checks requested Skill health', async () => {
    invokeMock.mockResolvedValue([])

    await getSkillTargetRoots()
    expect(invokeMock).toHaveBeenCalledWith('get_skill_target_roots')

    await checkSkillHealth(['skill-1'])
    expect(invokeMock).toHaveBeenCalledWith('check_skill_health', { ids: ['skill-1'] })
  })
})
