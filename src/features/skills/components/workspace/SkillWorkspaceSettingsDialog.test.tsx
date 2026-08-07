import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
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
})
