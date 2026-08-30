import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import i18n from '@/i18n'
import { SkillWorkspaceSettingsDialog } from './SkillWorkspaceSettingsDialog'

describe('SkillWorkspaceSettingsDialog', () => {
  it('adds a project source when randomUUID is unavailable and requires its path before saving', async () => {
    const user = userEvent.setup()
    const onSave = vi.fn()
    const cryptoDescriptor = Object.getOwnPropertyDescriptor(globalThis, 'crypto')
    Object.defineProperty(globalThis, 'crypto', {
      configurable: true,
      value: {},
    })

    try {
      render(
        <SkillWorkspaceSettingsDialog
          open
          preferences={{
            version: 3,
            sources: [],
            adapters: [],
            uiState: {
              projectOrder: [],
              expandedProjectIds: [],
              expandedToolGroupIds: [],
              expandedRootIds: [],
              groupSkillsByRoot: false,
            },
          }}
          busy={false}
          onOpenChange={vi.fn()}
          onBrowseDirectory={vi.fn()}
          onSave={onSave}
        />,
      )

      await user.click(screen.getByRole('button', { name: '项目集合目录' }))

      expect(screen.queryByText('尚未配置项目来源。')).not.toBeInTheDocument()
      expect(screen.getByRole('textbox')).toBeInTheDocument()

      await user.click(screen.getByRole('button', { name: '保存设置' }))
      expect(screen.getByRole('alert')).toHaveTextContent('请先为每个项目来源选择或填写目录')
      expect(onSave).not.toHaveBeenCalled()

      await user.type(screen.getByRole('textbox'), 'D:\\workspace')
      await user.click(screen.getByRole('button', { name: '保存设置' }))
      expect(onSave).toHaveBeenCalledWith([
        expect.objectContaining({ path: 'D:\\workspace', sourceType: 'scan-root', enabled: true }),
      ], [])
    } finally {
      if (cryptoDescriptor) Object.defineProperty(globalThis, 'crypto', cryptoDescriptor)
      else Reflect.deleteProperty(globalThis, 'crypto')
    }
  })

  it('keeps a custom key input focused while typing and validates adapter keys and paths', async () => {
    const user = userEvent.setup()
    const onSave = vi.fn()
    render(
      <SkillWorkspaceSettingsDialog
        open
        preferences={{
          version: 4,
          sources: [],
          adapters: [],
          uiState: { projectOrder: [], expandedProjectIds: [], expandedToolGroupIds: [], expandedRootIds: [], groupSkillsByRoot: false },
        }}
        busy={false}
        onOpenChange={vi.fn()}
        onBrowseDirectory={vi.fn()}
        onSave={onSave}
      />,
    )

    await user.click(screen.getByRole('button', { name: '自定义工具' }))
    const keyInput = screen.getByLabelText('工具 key')
    await user.clear(keyInput)
    await user.type(keyInput, 'my-tool')
    expect(keyInput).toHaveFocus()
    expect(keyInput).toHaveValue('my-tool')

    await user.clear(keyInput)
    await user.click(screen.getByRole('button', { name: '保存设置' }))
    expect(screen.getByRole('alert')).toHaveTextContent('非空 key')

    await user.type(keyInput, 'valid-tool')
    const patternInput = screen.getByLabelText('项目级 Skill 相对路径')
    await user.clear(patternInput)
    await user.type(patternInput, '../skills')
    await user.click(screen.getByRole('button', { name: '保存设置' }))
    expect(screen.getByRole('alert')).toHaveTextContent('安全的相对路径')

    await user.clear(patternInput)
    await user.type(patternInput, '.valid/skills')
    const globalPathInput = screen.getByLabelText('全局 Skill 路径')
    await user.type(globalPathInput, 'relative/skills')
    await user.click(screen.getByRole('button', { name: '保存设置' }))
    expect(screen.getByRole('alert')).toHaveTextContent('绝对路径或以 ~ 开头')
    expect(onSave).not.toHaveBeenCalled()
  })

  it('rejects duplicate custom adapter keys before saving', async () => {
    const user = userEvent.setup()
    const onSave = vi.fn()
    render(
      <SkillWorkspaceSettingsDialog
        open
        preferences={{
          version: 4,
          sources: [],
          adapters: [],
          uiState: { projectOrder: [], expandedProjectIds: [], expandedToolGroupIds: [], expandedRootIds: [], groupSkillsByRoot: false },
        }}
        busy={false}
        onOpenChange={vi.fn()}
        onBrowseDirectory={vi.fn()}
        onSave={onSave}
      />,
    )

    await user.click(screen.getByRole('button', { name: '自定义工具' }))
    await user.click(screen.getByRole('button', { name: '自定义工具' }))
    const keyInputs = screen.getAllByLabelText('工具 key')
    await user.clear(keyInputs[0])
    await user.type(keyInputs[0], 'same')
    await user.clear(keyInputs[1])
    await user.type(keyInputs[1], 'SAME')
    await user.click(screen.getByRole('button', { name: '保存设置' }))

    expect(screen.getByRole('alert')).toHaveTextContent('key 不能重复')
    expect(onSave).not.toHaveBeenCalled()
  })

  it('renders English copy after switching language to en-US', async () => {
    const user = userEvent.setup()
    await i18n.changeLanguage('en-US')
    try {
      render(
        <SkillWorkspaceSettingsDialog
          open
          preferences={{
            version: 4,
            sources: [],
            adapters: [],
            uiState: { projectOrder: [], expandedProjectIds: [], expandedToolGroupIds: [], expandedRootIds: [], groupSkillsByRoot: false },
          }}
          busy={false}
          onOpenChange={vi.fn()}
          onBrowseDirectory={vi.fn()}
          onSave={vi.fn()}
        />,
      )

      expect(screen.getByText('Project & AI Tool Settings')).toBeInTheDocument()
      expect(screen.getByText('Project Sources')).toBeInTheDocument()
      expect(screen.getByRole('button', { name: 'Project collection directory' })).toBeInTheDocument()
      expect(screen.getByRole('button', { name: 'Save settings' })).toBeInTheDocument()

      await user.click(screen.getByRole('button', { name: 'Custom tool' }))
      expect(screen.getByLabelText('Tool key')).toBeInTheDocument()
      expect(screen.getByText('Scan Skills recursively')).toBeInTheDocument()
      expect(screen.getByLabelText('Enable tool Custom AI tool')).toBeInTheDocument()
    } finally {
      await i18n.changeLanguage('zh-CN')
    }
  })
})
