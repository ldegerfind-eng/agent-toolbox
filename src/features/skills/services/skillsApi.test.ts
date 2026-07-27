import { beforeEach, describe, expect, it, vi } from 'vitest'

const { invokeMock } = vi.hoisted(() => ({
  invokeMock: vi.fn(),
}))

vi.mock('@tauri-apps/api/core', () => ({
  invoke: invokeMock,
}))

import { adoptScannedSkills, inspectSkillPath, scanSkillInventory } from './skillsApi'

describe('skills scan service contract', () => {
  beforeEach(() => {
    invokeMock.mockReset()
  })

  it('passes the all-projects mode to the scan command', async () => {
    invokeMock.mockResolvedValue({ candidates: [], warnings: [] })

    await scanSkillInventory('scan-1', true)

    expect(invokeMock).toHaveBeenCalledWith('scan_skill_inventory', {
      scanId: 'scan-1',
      scanAllProjects: true,
    })
  })

  it('keeps the same scan scope when adopting selected candidates', async () => {
    invokeMock.mockResolvedValue([])

    await adoptScannedSkills(['D:\\work\\demo\\.agents\\skills\\review'], true)

    expect(invokeMock).toHaveBeenCalledWith('adopt_scanned_skills', {
      paths: ['D:\\work\\demo\\.agents\\skills\\review'],
      scanAllProjects: true,
    })
  })

  it('passes a dropped Skill path to the inspection command', async () => {
    invokeMock.mockResolvedValue({ name: 'review-pack' })

    await inspectSkillPath('D:\\skills\\review-pack\\SKILL.md')

    expect(invokeMock).toHaveBeenCalledWith('inspect_skill_path', {
      path: 'D:\\skills\\review-pack\\SKILL.md',
    })
  })
})
