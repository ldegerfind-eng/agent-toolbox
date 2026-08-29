import { describe, expect, it, vi } from 'vitest'

const invokeMock = vi.hoisted(() => vi.fn())

vi.mock('@tauri-apps/api/core', () => ({ invoke: invokeMock }))

import {
  collectWorkspaceSkills,
  listScannedSkillPackageFiles,
  openScannedToolRoot,
  readScannedSkillContent,
  readScannedSkillPackageFile,
  revealScannedSkill,
  scanSkillWorkspaces,
} from './skillWorkspaceApi'
import type { SkillWorkspaceSnapshot } from '../types/workspace'

describe('skillWorkspaceApi', () => {
  it('uses snapshot identity for scan content and system locations', async () => {
    invokeMock.mockResolvedValue(undefined)
    await scanSkillWorkspaces('scan-1')
    await readScannedSkillContent('snapshot-1', 'skill-a')
    await listScannedSkillPackageFiles('snapshot-1', 'skill-a')
    await readScannedSkillPackageFile('snapshot-1', 'skill-a', 'references/guide.md')
    await revealScannedSkill('snapshot-1', 'skill-a')
    await openScannedToolRoot('snapshot-1', 'root-a')

    expect(invokeMock).toHaveBeenNthCalledWith(1, 'scan_skill_workspaces', { scanId: 'scan-1' })
    expect(invokeMock).toHaveBeenNthCalledWith(2, 'read_scanned_skill_content', { snapshotId: 'snapshot-1', skillId: 'skill-a' })
    expect(invokeMock).toHaveBeenNthCalledWith(3, 'list_scanned_skill_package_files', { snapshotId: 'snapshot-1', skillId: 'skill-a' })
    expect(invokeMock).toHaveBeenNthCalledWith(4, 'read_scanned_skill_package_file', { snapshotId: 'snapshot-1', skillId: 'skill-a', path: 'references/guide.md' })
    expect(invokeMock).toHaveBeenNthCalledWith(5, 'reveal_scanned_skill', { snapshotId: 'snapshot-1', skillId: 'skill-a' })
    expect(invokeMock).toHaveBeenNthCalledWith(6, 'open_scanned_tool_root', { snapshotId: 'snapshot-1', rootId: 'root-a' })
  })

  it('collects project and global Skills without using display names as identities', () => {
    const snapshot = {
      projects: [{ toolGroups: [{ skills: [{ skillId: 'd:/project/.agents/skills/writing' }] }] }],
      globalSkills: { toolGroups: [{ skills: [{ skillId: 'd:/users/me/.claude/skills/writing' }] }] },
    } as unknown as SkillWorkspaceSnapshot

    expect(collectWorkspaceSkills(snapshot).map((skill) => skill.skillId)).toEqual([
      'd:/project/.agents/skills/writing',
      'd:/users/me/.claude/skills/writing',
    ])
  })
})
