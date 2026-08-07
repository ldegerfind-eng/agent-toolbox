import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import AddSkillDialog from './AddSkillDialog'

const { getSkillTargetRootsMock, inspectSkillPathMock, openDialogMock, onDragDropEventMock } = vi.hoisted(() => ({
  getSkillTargetRootsMock: vi.fn(),
  inspectSkillPathMock: vi.fn(),
  openDialogMock: vi.fn(),
  onDragDropEventMock: vi.fn(),
}))

vi.mock('../services/skillsApi', () => ({
  getSkillTargetRoots: getSkillTargetRootsMock,
  inspectSkillPath: inspectSkillPathMock,
}))

vi.mock('@tauri-apps/plugin-dialog', () => ({
  open: openDialogMock,
}))

vi.mock('@tauri-apps/api/webviewWindow', () => ({
  getCurrentWebviewWindow: () => ({ onDragDropEvent: onDragDropEventMock }),
}))

describe('AddSkillDialog', () => {
  beforeEach(() => {
    inspectSkillPathMock.mockReset()
    getSkillTargetRootsMock.mockReset()
    getSkillTargetRootsMock.mockResolvedValue([])
    openDialogMock.mockReset()
    onDragDropEventMock.mockReset()
    onDragDropEventMock.mockResolvedValue(vi.fn())
  })

  it('fills the form from a selected Skill directory before saving', async () => {
    const user = userEvent.setup()
    const onSubmit = vi.fn().mockResolvedValue(undefined)
    openDialogMock.mockResolvedValue('D:\\skills\\review-pack')
    inspectSkillPathMock.mockResolvedValue({
      name: 'review-pack',
      description: 'Review pull requests',
      tags: ['review', 'quality'],
      central_path: 'D:\\skills\\review-pack',
      target_path: 'D:\\skills\\review-pack',
      source_root: 'D:\\skills',
      source_relative_path: 'review-pack',
      source_health: 'ok',
      last_scanned_at: '2026-07-27T00:00:00Z',
    })

    render(<AddSkillDialog open onClose={vi.fn()} onSubmit={onSubmit} />)

    await user.click(screen.getByRole('button', { name: '选择 Skill 文件夹自动识别' }))

    await waitFor(() => expect(inspectSkillPathMock).toHaveBeenCalledWith('D:\\skills\\review-pack'))
    expect(screen.getByPlaceholderText('my-code-review-skill')).toHaveValue('review-pack')
    expect(screen.getByPlaceholderText('AI-powered code review skill')).toHaveValue('Review pull requests')
    expect(screen.getAllByDisplayValue('D:\\skills\\review-pack')).toHaveLength(2)

    await user.click(screen.getByRole('button', { name: '保存' }))

    await waitFor(() => expect(onSubmit).toHaveBeenCalledWith(expect.objectContaining({
      name: 'review-pack',
      description: 'Review pull requests',
      source_type: 'local',
      central_path: 'D:\\skills\\review-pack',
      target_path: 'D:\\skills\\review-pack',
      tags: ['review', 'quality'],
      source_root: 'D:\\skills',
      source_relative_path: 'review-pack',
    })))
  })

  it('fills the form when SKILL.md is dropped into the dialog', async () => {
    inspectSkillPathMock.mockResolvedValue({
      name: 'dropped-pack',
      tags: [],
      central_path: 'D:\\skills\\dropped-pack',
      target_path: 'D:\\skills\\dropped-pack',
      source_root: 'D:\\skills',
      source_relative_path: 'dropped-pack',
      source_health: 'ok',
      last_scanned_at: '2026-07-27T00:00:00Z',
    })

    render(<AddSkillDialog open onClose={vi.fn()} onSubmit={vi.fn()} />)

    await waitFor(() => expect(onDragDropEventMock).toHaveBeenCalledTimes(1))
    const onDrop = onDragDropEventMock.mock.calls[0][0]
    await onDrop({
      payload: {
        type: 'drop',
        paths: ['D:\\skills\\dropped-pack\\SKILL.md'],
      },
    })

    expect(inspectSkillPathMock).toHaveBeenCalledWith('D:\\skills\\dropped-pack\\SKILL.md')
    expect(screen.getByPlaceholderText('my-code-review-skill')).toHaveValue('dropped-pack')
  })

  it('keeps a display name while generating a safe Git deployment directory', async () => {
    const user = userEvent.setup()
    const onSubmit = vi.fn().mockResolvedValue(undefined)
    getSkillTargetRootsMock.mockResolvedValue(['D:\\workspace\\.agents\\skills'])

    render(<AddSkillDialog open onClose={vi.fn()} onSubmit={onSubmit} />)

    await user.click(screen.getByRole('combobox'))
    await user.click(screen.getByRole('option', { name: 'Git' }))
    await waitFor(() => expect(getSkillTargetRootsMock).toHaveBeenCalled())

    await user.type(screen.getByPlaceholderText('my-code-review-skill'), 'repo review / API: security')
    await user.type(screen.getByPlaceholderText('https://github.com/user/skill-repo'), 'https://github.com/example/repo-review.git')
    await user.selectOptions(screen.getByRole('combobox', { name: '同步目标根目录' }), 'D:\\workspace\\.agents\\skills')

    expect(screen.getByPlaceholderText('my-code-review-skill')).toHaveValue('repo review / API: security')
    expect(screen.getByPlaceholderText('选择目标根目录后自动生成')).toHaveValue('D:\\workspace\\.agents\\skills\\repo review-API-security')
    await user.click(screen.getByRole('button', { name: '保存' }))

    await waitFor(() => expect(onSubmit).toHaveBeenCalledWith(expect.objectContaining({
      name: 'repo review / API: security',
      source_type: 'git',
      source_url: 'https://github.com/example/repo-review.git',
      target_path: 'D:\\workspace\\.agents\\skills\\repo review-API-security',
    })))
  })
})
