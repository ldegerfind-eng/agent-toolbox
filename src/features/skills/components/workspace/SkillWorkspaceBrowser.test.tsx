import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { SkillWorkspaceBrowser } from './SkillWorkspaceBrowser'
import type { SkillWorkspacePreferences, SkillWorkspaceSnapshot } from '../../types/workspace'

const {
  getPreferencesMock,
  listPackageMock,
  openRootMock,
  openWorkspaceMock,
  readContentMock,
  readPackageFileMock,
  revealSkillMock,
  saveConfigurationMock,
  saveUiStateMock,
  scanWorkspacesMock,
} = vi.hoisted(() => ({
  getPreferencesMock: vi.fn(),
  listPackageMock: vi.fn(),
  openRootMock: vi.fn(),
  openWorkspaceMock: vi.fn(),
  readContentMock: vi.fn(),
  readPackageFileMock: vi.fn(),
  revealSkillMock: vi.fn(),
  saveConfigurationMock: vi.fn(),
  saveUiStateMock: vi.fn(),
  scanWorkspacesMock: vi.fn(),
}))

vi.mock('../../services/skillWorkspaceApi', () => ({
  getSkillWorkspacePreferences: getPreferencesMock,
  scanSkillWorkspaces: scanWorkspacesMock,
  readScannedSkillContent: readContentMock,
  listScannedSkillPackageFiles: listPackageMock,
  readScannedSkillPackageFile: readPackageFileMock,
  revealScannedSkill: revealSkillMock,
  openScannedWorkspaceDirectory: openWorkspaceMock,
  openScannedToolRoot: openRootMock,
  openScannedSkillFile: vi.fn(),
  saveSkillWorkspaceUiState: saveUiStateMock,
  saveSkillWorkspaceConfiguration: saveConfigurationMock,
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
    readPackageFileMock.mockResolvedValue('# Package file')
    listPackageMock.mockResolvedValue({ entries: [{ path: 'SKILL.md', isDir: false, previewable: true }], complete: true })
    saveUiStateMock.mockResolvedValue(preferences)
    saveConfigurationMock.mockResolvedValue(preferences)
  })

  it('renders a filesystem-style project directory tree without tool classifications', async () => {
    const user = userEvent.setup()
    render(<SkillWorkspaceBrowser />)

    await user.click(await screen.findByRole('button', { name: '扫描项目 Skill' }))

    expect(await screen.findByText('my-project')).toBeInTheDocument()
    expect(screen.queryByText('Claude Code')).not.toBeInTheDocument()
    expect(screen.queryByText('Agent Skills / Codex')).not.toBeInTheDocument()
    expect(screen.queryByText('未分类')).not.toBeInTheDocument()
    expect(screen.getByRole('button', { name: '收起目录 .claude' })).toBeInTheDocument()
    expect(screen.getByRole('button', { name: '收起目录 .agents' })).toBeInTheDocument()
    expect(screen.getByRole('button', { name: '收起目录 superpower-tools' })).toBeInTheDocument()
    expect(screen.getByText('writing')).toBeInTheDocument()
    expect(screen.getByText('brainstorming')).toBeInTheDocument()
    expect(screen.getByText('已扫描 8 个唯一目录，发现 1 个项目和 2 个项目 Skill。')).toBeInTheDocument()
    expect(screen.getByLabelText('my-project 包含 2 个 Skill')).toHaveTextContent('2')
    expect(screen.getByLabelText('superpower-tools 包含 1 个 Skill')).toHaveTextContent('1')

    await user.click(screen.getByRole('button', { name: '收起项目 my-project' }))
    expect(screen.queryByText('brainstorming')).not.toBeInTheDocument()
    expect(screen.getByText('选择一个 Skill')).toBeInTheDocument()
    expect(openWorkspaceMock).not.toHaveBeenCalled()
  })

  it('shows directory details when an intermediate folder is selected', async () => {
    const user = userEvent.setup()
    render(<SkillWorkspaceBrowser />)

    await user.click(await screen.findByRole('button', { name: '扫描项目 Skill' }))
    await user.click(screen.getByRole('button', { name: '收起目录 superpower-tools' }))

    expect(screen.getByLabelText('目录详情')).toHaveTextContent('superpower-tools')
    expect(screen.getByLabelText('目录详情')).toHaveTextContent('包含 1 个 Skill')
    expect(screen.getByLabelText('目录详情')).toHaveTextContent('D:\\demo\\ai-coding\\my-project\\superpower-tools')
    expect(screen.queryByText('选择一个 Skill')).not.toBeInTheDocument()
  })

  it('hides empty projects by default and lets the user reveal them', async () => {
    const user = userEvent.setup()
    scanWorkspacesMock.mockResolvedValue({
      ...snapshot,
      projects: [
        ...snapshot.projects,
        {
          ...snapshot.projects[0],
          projectId: 'd:\\demo\\ai-coding\\empty-project',
          projectName: 'empty-project',
          projectRoot: 'D:\\demo\\ai-coding\\empty-project',
          toolGroups: [],
          skillCount: 0,
        },
      ],
    })
    render(<SkillWorkspaceBrowser />)

    await user.click(await screen.findByRole('button', { name: '扫描项目 Skill' }))

    expect(screen.queryByText('empty-project')).not.toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: '显示空项目（1）' }))
    expect(screen.getByText('empty-project')).toBeInTheDocument()
    expect(screen.getByRole('button', { name: '隐藏空项目' })).toBeInTheDocument()
  })

  it('renders a first-level Skill as project, Skill folder, then SKILL.md', async () => {
    const user = userEvent.setup()
    const goodTalk = {
      ...brainstorming,
      skillId: 'd:\\demo\\project\\good-talk',
      projectId: 'd:\\demo\\project',
      projectName: 'project',
      projectRoot: 'D:\\demo\\project',
      rootId: 'd:\\demo\\project',
      skillsRoot: 'D:\\demo\\project',
      skillFolderName: 'good-talk',
      skillDisplayName: 'good-talk',
      skillPath: 'D:\\demo\\project\\good-talk',
      skillFilePath: 'D:\\demo\\project\\good-talk\\SKILL.md',
      relativeToProject: 'good-talk',
      relativeToSkillsRoot: 'good-talk',
    }
    scanWorkspacesMock.mockResolvedValue({
      ...snapshot,
      projects: [{
        ...snapshot.projects[0],
        projectId: goodTalk.projectId,
        projectName: 'project',
        projectRoot: goodTalk.projectRoot,
        skillCount: 1,
        toolGroups: [{
          ...snapshot.projects[0].toolGroups[0],
          projectId: goodTalk.projectId,
          roots: [],
          skills: [goodTalk],
          skillCount: 1,
        }],
      }],
    })
    render(<SkillWorkspaceBrowser />)

    await user.click(await screen.findByRole('button', { name: '扫描项目 Skill' }))

    expect(screen.getByText('project')).toBeInTheDocument()
    expect(screen.getByRole('button', { name: '选择 Skill good-talk' })).toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: '展开 Skill 目录 good-talk' }))
    expect(await screen.findByRole('button', { name: '预览文件 SKILL.md' })).toHaveTextContent('SKILL.md')
    expect(listPackageMock).toHaveBeenCalledWith('snapshot-1', goodTalk.skillId)
  })

  it('shows the real package contents when the project root itself is a Skill', async () => {
    const user = userEvent.setup()
    const rootSkill = {
      ...brainstorming,
      skillId: 'd:\\demo\\good-talk',
      projectId: 'd:\\demo\\good-talk',
      projectName: 'good-talk',
      projectRoot: 'D:\\demo\\good-talk',
      rootId: 'd:\\demo\\good-talk',
      skillsRoot: 'D:\\demo\\good-talk',
      skillFolderName: 'good-talk',
      skillDisplayName: 'good-talk',
      skillPath: 'D:\\demo\\good-talk',
      realSkillPath: 'D:\\demo\\good-talk',
      skillFilePath: 'D:\\demo\\good-talk\\SKILL.md',
      relativeToProject: '',
      relativeToSkillsRoot: '',
    }
    listPackageMock.mockResolvedValue({
      entries: [
        { path: 'references', isDir: true, previewable: false },
        { path: 'references/沟通.md', isDir: false, previewable: true },
        { path: 'README.md', isDir: false, previewable: true },
        { path: 'SKILL.md', isDir: false, previewable: true },
      ],
      complete: true,
    })
    scanWorkspacesMock.mockResolvedValue({
      ...snapshot,
      projects: [{
        ...snapshot.projects[0],
        projectId: rootSkill.projectId,
        projectName: rootSkill.projectName,
        projectRoot: rootSkill.projectRoot,
        skillCount: 1,
        toolGroups: [{ ...snapshot.projects[0].toolGroups[0], projectId: rootSkill.projectId, roots: [], skills: [rootSkill], skillCount: 1 }],
      }],
    })
    render(<SkillWorkspaceBrowser />)

    await user.click(await screen.findByRole('button', { name: '扫描项目 Skill' }))

    expect(await screen.findByText('references')).toBeInTheDocument()
    expect(screen.getByRole('button', { name: '预览文件 references/沟通.md' })).toBeInTheDocument()
    expect(screen.getByRole('button', { name: '预览文件 README.md' })).toBeInTheDocument()
    expect(screen.getByRole('button', { name: '预览文件 SKILL.md' })).toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: '预览文件 README.md' }))
    await waitFor(() => expect(readPackageFileMock).toHaveBeenCalledWith('snapshot-1', rootSkill.skillId, 'README.md'))
    expect(screen.getByText(/Package file/)).toBeInTheDocument()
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

  it('opens the selected physical directory directly from its explorer node', async () => {
    const user = userEvent.setup()
    render(<SkillWorkspaceBrowser />)
    await user.click(await screen.findByRole('button', { name: '扫描项目 Skill' }))

    await user.click(screen.getByRole('button', { name: `打开目录 ${brainstorming.skillsRoot}` }))

    await waitFor(() => expect(openRootMock).toHaveBeenCalledWith('snapshot-1', brainstorming.rootId))
  })

  it('shows snapshot warnings without changing ProjectTree', async () => {
    const user = userEvent.setup()
    scanWorkspacesMock.mockResolvedValue({ ...snapshot, warnings: ['无法读取来源 D:\\missing'] })
    render(<SkillWorkspaceBrowser />)

    await user.click(await screen.findByRole('button', { name: '扫描项目 Skill' }))

    expect(await screen.findByRole('status', { name: '扫描警告' })).toHaveTextContent('无法读取来源 D:\\missing')
  })

  it('keeps the latest Skill preview when content requests resolve out of order', async () => {
    const user = userEvent.setup()
    let resolveFirst!: (value: string) => void
    let resolveSecond!: (value: string) => void
    readContentMock
      .mockReturnValueOnce(new Promise<string>((resolve) => { resolveFirst = resolve }))
      .mockReturnValueOnce(new Promise<string>((resolve) => { resolveSecond = resolve }))
    render(<SkillWorkspaceBrowser />)
    await user.click(await screen.findByRole('button', { name: '扫描项目 Skill' }))

    await user.click(screen.getByRole('button', { name: '选择 Skill writing' }))
    await user.click(screen.getByRole('button', { name: '选择 Skill brainstorming' }))
    resolveSecond('# B latest')
    expect(await screen.findByText(/B latest/)).toBeInTheDocument()
    resolveFirst('# A stale')

    await waitFor(() => expect(screen.queryByText(/A stale/)).not.toBeInTheDocument())
    expect(screen.getByText(/B latest/)).toBeInTheDocument()
  })

  it('serializes UI state saves so an older request cannot finish after a newer write', async () => {
    const user = userEvent.setup()
    let resolveFirst!: (value: SkillWorkspacePreferences) => void
    saveUiStateMock
      .mockReturnValueOnce(new Promise<SkillWorkspacePreferences>((resolve) => { resolveFirst = resolve }))
      .mockResolvedValue(preferences)
    render(<SkillWorkspaceBrowser />)
    await user.click(await screen.findByRole('button', { name: '扫描项目 Skill' }))
    await waitFor(() => expect(saveUiStateMock).toHaveBeenCalledTimes(1))

    await user.click(screen.getByRole('button', { name: '收起目录 .claude' }))
    expect(saveUiStateMock).toHaveBeenCalledTimes(1)
    resolveFirst(preferences)

    await waitFor(() => expect(saveUiStateMock).toHaveBeenCalledTimes(2))
    expect(saveUiStateMock.mock.calls[1][0].expandedRootIds).not.toContain(`${brainstorming.projectId}:.claude`)
  })

  it('invalidates the snapshot and selected content after workspace configuration is saved', async () => {
    const user = userEvent.setup()
    render(<SkillWorkspaceBrowser />)
    await user.click(await screen.findByRole('button', { name: '扫描项目 Skill' }))
    await user.click(screen.getByRole('button', { name: '选择 Skill brainstorming' }))
    expect(await screen.findByText(/Safe preview/)).toBeInTheDocument()

    await user.click(screen.getByRole('button', { name: '项目与工具设置' }))
    await user.click(screen.getByRole('button', { name: '保存设置' }))

    await waitFor(() => expect(saveConfigurationMock).toHaveBeenCalledWith(preferences.sources, preferences.adapters))
    expect(screen.queryByText('my-project')).not.toBeInTheDocument()
    expect(screen.queryByText(/Safe preview/)).not.toBeInTheDocument()
    expect(screen.getByText('选择一个 Skill')).toBeInTheDocument()
    expect(screen.getByText('配置已更新，请重新扫描')).toBeInTheDocument()
  })
})
