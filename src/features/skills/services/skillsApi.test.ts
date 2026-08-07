import { beforeEach, describe, expect, it, vi } from 'vitest'

const { invokeMock } = vi.hoisted(() => ({
  invokeMock: vi.fn(),
}))

vi.mock('@tauri-apps/api/core', () => ({
  invoke: invokeMock,
}))

import { adoptScannedSkills, checkSkillHealth, deleteSkills, getSkillTargetRoots, inspectSkillPath, openScannedSkillLocation, scanSkillInventory } from './skillsApi'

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

  it('opens project and Skill directories through the scan command', async () => {
    invokeMock.mockResolvedValue(undefined)

    await openScannedSkillLocation('D:\\work\\project', false)
    expect(invokeMock).toHaveBeenLastCalledWith('open_scanned_skill_location', {
      path: 'D:\\work\\project',
      reveal: false,
    })

    await openScannedSkillLocation('D:\\work\\project\\skills\\review', false)
    expect(invokeMock).toHaveBeenLastCalledWith('open_scanned_skill_location', {
      path: 'D:\\work\\project\\skills\\review',
      reveal: false,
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

  it('deletes a selected batch through the dedicated command', async () => {
    invokeMock.mockResolvedValue(['skill-1', 'skill-2'])

    await expect(deleteSkills(['skill-1', 'skill-2'])).resolves.toEqual(['skill-1', 'skill-2'])
    expect(invokeMock).toHaveBeenCalledWith('delete_skills', { ids: ['skill-1', 'skill-2'] })
  })

  it('loads target roots and returns structured requested Skill health', async () => {
    const result = { checked: [{ id: 'skill-1' }], removedIds: ['skill-2'] }
    invokeMock.mockResolvedValue(result)

    await getSkillTargetRoots()
    expect(invokeMock).toHaveBeenCalledWith('get_skill_target_roots')

    await expect(checkSkillHealth(['skill-1'])).resolves.toEqual(result)
    expect(invokeMock).toHaveBeenCalledWith('check_skill_health', { ids: ['skill-1'] })
  })
})
