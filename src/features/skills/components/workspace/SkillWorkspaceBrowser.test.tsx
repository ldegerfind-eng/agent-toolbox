import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { SkillWorkspaceBrowser } from './SkillWorkspaceBrowser'
import type { SkillWorkspacePreferences, SkillWorkspaceSnapshot } from '../../types/workspace'

const {
  getPreferencesMock,
  openRootMock,
  openWorkspaceMock,
  readContentMock,
  revealSkillMock,
  saveUiStateMock,
  scanWorkspacesMock,
} = vi.hoisted(() => ({
  getPreferencesMock: vi.fn(),
  openRootMock: vi.fn(),
  openWorkspaceMock: vi.fn(),
  readContentMock: vi.fn(),
  revealSkillMock: vi.fn(),
  saveUiStateMock: vi.fn(),
  scanWorkspacesMock: vi.fn(),
}))

vi.mock('../../services/skillWorkspaceApi', () => ({
  getSkillWorkspacePreferences: getPreferencesMock,
  scanSkillWorkspaces: scanWorkspacesMock,
  readScannedSkillContent: readContentMock,
  revealScannedSkill: revealSkillMock,
  openScannedWorkspaceDirectory: openWorkspaceMock,
  openScannedToolRoot: openRootMock,
  openScannedSkillFile: vi.fn(),
  saveSkillWorkspaceUiState: saveUiStateMock,
  saveSkillWorkspaceSources: vi.fn(),
  saveSkillWorkspaceAdapters: vi.fn(),
}))

vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn() }))
vi.mock('@/features/discovery/hooks/useScanProgress', () => ({
  useScanProgress: () => ({ begin: () => 'scan-1', finish: vi.fn(), cancel: vi.fn(), cancelling: false, progress: null }),
}))

const preferences: SkillWorkspacePreferences = {
  version: 3,
  sources: [{ id: 'root-1', path: 'D:\\demo\\ai-coding', sourceType: 'scan-root', enabled: true }],
  adapters: [],
  uiState: { projectOrder: [], expandedProjectIds: [], expandedToolGroupIds: [], expandedRootIds: [], groupSkillsByRoot: false },
}

const brainstorming = {
  skillId: 'd:\\demo\\ai-coding\\my-project\\superpower-tools\\.agents\\skills\\brainstorming',
  workspaceType: 'project' as const,
  projectId: 'd:\\demo\\ai-coding\\my-project',
  projectName: 'my-project',
  projectRoot: 'D:\\demo\\ai-coding\\my-project',
  toolKey: 'agent-skills',
  toolName: 'Agent Skills / Codex',
  compatibleToolKeys: ['codex', 'gemini-cli'],
  rootId: 'd:\\demo\\ai-coding\\my-project\\superpower-tools\\.agents\\skills',
  skillsRoot: 'D:\\demo\\ai-coding\\my-project\\superpower-tools\\.agents\\skills',
  skillFolderName: 'brainstorming',
  skillDisplayName: 'Brainstorming',
  skillPath: 'D:\\demo\\ai-coding\\my-project\\superpower-tools\\.agents\\skills\\brainstorming',
  realSkillPath: 'D:\\demo\\ai-coding\\my-project\\superpower-tools\\.agents\\skills\\brainstorming',
  skillFilePath: 'D:\\demo\\ai-coding\\my-project\\superpower-tools\\.agents\\skills\\brainstorming\\SKILL.md',
  relativeToProject: 'superpower-tools/.agents/skills/brainstorming',
  relativeToSkillsRoot: 'brainstorming',
  description: 'Generate alternatives',
  frontmatter: { name: 'Brainstorming' },
  valid: true,
}

const snapshot: SkillWorkspaceSnapshot = {
  snapshotId: 'snapshot-1',
  scannedAt: '2026-08-02T00:00:00Z',
  projects: [{
    projectId: brainstorming.projectId,
    projectName: 'my-project',
    projectRoot: brainstorming.projectRoot,
    sourceType: 'scan-root',
    scanRoot: 'D:\\demo\\ai-coding',
    skillCount: 2,
    scanErrors: [],
    toolGroups: [
      {
        groupId: `${brainstorming.projectId}:claude-code`,
        projectId: brainstorming.projectId,
        toolKey: 'claude-code',
        toolName: 'Claude Code',
        toolOrder: 10,
        sharedDirectory: false,
        compatibleToolKeys: [],
        roots: [{ rootId: 'd:\\demo\\ai-coding\\my-project\\.claude\\skills', projectId: brainstorming.projectId, toolKey: 'claude-code', toolName: 'Claude Code', skillsRoot: 'D:\\demo\\ai-coding\\my-project\\.claude\\skills', realSkillsRoot: 'D:\\demo\\ai-coding\\my-project\\.claude\\skills', relativeSkillsRoot: '.claude/skills' }],
        skills: [{ ...brainstorming, skillId: 'd:\\demo\\ai-coding\\my-project\\.claude\\skills\\writing', toolKey: 'claude-code', toolName: 'Claude Code', rootId: 'd:\\demo\\ai-coding\\my-project\\.claude\\skills', skillsRoot: 'D:\\demo\\ai-coding\\my-project\\.claude\\skills', skillFolderName: 'writing', skillDisplayName: 'writing', skillPath: 'D:\\demo\\ai-coding\\my-project\\.claude\\skills\\writing', skillFilePath: 'D:\\demo\\ai-coding\\my-project\\.claude\\skills\\writing\\SKILL.md', relativeToProject: '.claude/skills/writing' }],
        skillCount: 1,
      },
      {
        groupId: `${brainstorming.projectId}:agent-skills`,
        projectId: brainstorming.projectId,
        toolKey: 'agent-skills',
        toolName: 'Agent Skills / Codex',
        toolOrder: 20,
        sharedDirectory: true,
        compatibleToolKeys: brainstorming.compatibleToolKeys,
        roots: [
          { rootId: 'd:\\demo\\ai-coding\\my-project\\.agents\\skills', projectId: brainstorming.projectId, toolKey: 'agent-skills', toolName: 'Agent Skills / Codex', skillsRoot: 'D:\\demo\\ai-coding\\my-project\\.agents\\skills', realSkillsRoot: 'D:\\demo\\ai-coding\\my-project\\.agents\\skills', relativeSkillsRoot: '.agents/skills' },
          { rootId: brainstorming.rootId, projectId: brainstorming.projectId, toolKey: 'agent-skills', toolName: 'Agent Skills / Codex', skillsRoot: brainstorming.skillsRoot, realSkillsRoot: brainstorming.skillsRoot, relativeSkillsRoot: 'superpower-tools/.agents/skills' },
        ],
        skills: [brainstorming],
        skillCount: 1,
      },
    ],
  }],
  globalSkills: { workspaceType: 'global', toolGroups: [], skillCount: 0, scanErrors: [] },
  warnings: [],
  complete: true,
  scannedDirectories: 8,
}

describe('SkillWorkspaceBrowser', () => {
  beforeEach(() => {
    vi.clearAllMocks()
    getPreferencesMock.mockResolvedValue(preferences)
    scanWorkspacesMock.mockResolvedValue(snapshot)
    readContentMock.mockResolvedValue('# Brainstorming\nSafe preview')
    saveUiStateMock.mockResolvedValue(preferences)
  })

  it('renders project → tool → Skill from the latest snapshot and keeps counts tied to those groups', async () => {
    const user = userEvent.setup()
    render(<SkillWorkspaceBrowser />)

    await user.click(await screen.findByRole('button', { name: '扫描项目 Skill' }))

    expect(await screen.findByText('my-project')).toBeInTheDocument()
    expect(screen.getByText('Claude Code')).toBeInTheDocument()
    expect(screen.getByText('Agent Skills / Codex')).toBeInTheDocument()
    expect(screen.getByText('writing')).toBeInTheDocument()
    expect(screen.getByText('brainstorming')).toBeInTheDocument()
    expect(screen.getByRole('button', { name: '收起项目 my-project' })).toHaveTextContent('2')
    expect(screen.getByRole('button', { name: '收起工具 Agent Skills / Codex' })).toHaveTextContent('1')

    await user.click(screen.getByRole('button', { name: '收起项目 my-project' }))
    expect(screen.queryByText('brainstorming')).not.toBeInTheDocument()
    expect(screen.getByText('选择一个 Skill')).toBeInTheDocument()
    expect(openWorkspaceMock).not.toHaveBeenCalled()
  })

  it('allows scanning enabled global AI-tool paths without a project source', async () => {
    const user = userEvent.setup()
    getPreferencesMock.mockResolvedValue({
      ...preferences,
      sources: [],
      adapters: [{
        key: 'cursor',
        displayName: 'Cursor',
        projectSkillPatterns: ['.cursor/skills'],
        globalSkillPaths: ['~/.cursor/skills'],
        sharedDirectory: false,
        compatibleToolKeys: [],
        recursiveSkills: true,
        enabled: true,
        custom: false,
        order: 30,
      }],
    })
    render(<SkillWorkspaceBrowser />)

    await user.click(await screen.findByRole('button', { name: '扫描项目 Skill' }))

    expect(scanWorkspacesMock).toHaveBeenCalledWith('scan-1')
  })

  it('selects and previews a Skill without external side effects, then reveals its own real path only from the location button', async () => {
    const user = userEvent.setup()
    const log = vi.spyOn(console, 'log').mockImplementation(() => undefined)
    render(<SkillWorkspaceBrowser />)
    await user.click(await screen.findByRole('button', { name: '扫描项目 Skill' }))

    await user.click(screen.getByRole('button', { name: '选择 Skill brainstorming' }))
    await waitFor(() => expect(readContentMock).toHaveBeenCalledWith('snapshot-1', brainstorming.skillId))
    expect(revealSkillMock).not.toHaveBeenCalled()
    expect(screen.getByText(/Safe preview/)).toBeInTheDocument()

    await user.click(screen.getByRole('button', { name: '定位 Skill brainstorming' }))
    await waitFor(() => expect(revealSkillMock).toHaveBeenCalledWith('snapshot-1', brainstorming.skillId))
    expect(log).toHaveBeenCalledWith('Reveal Skill', expect.objectContaining({
      skillFolderName: 'brainstorming',
      skillPath: brainstorming.skillPath,
      skillFilePath: brainstorming.skillFilePath,
    }))
    log.mockRestore()
  })

  it('opens a chosen root when one tool group has multiple physical roots', async () => {
    const user = userEvent.setup()
    render(<SkillWorkspaceBrowser />)
    await user.click(await screen.findByRole('button', { name: '扫描项目 Skill' }))

    await user.click(screen.getByRole('button', { name: '选择 Agent Skills / Codex 的来源目录' }))
    await user.click(screen.getByRole('button', { name: 'superpower-tools/.agents/skills' }))

    await waitFor(() => expect(openRootMock).toHaveBeenCalledWith('snapshot-1', brainstorming.rootId))
  })
})
