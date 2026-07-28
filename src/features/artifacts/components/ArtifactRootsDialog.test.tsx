import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import ArtifactRootsDialog from './ArtifactRootsDialog'
import { getArtifactCopy } from '../copy'

const { openDialogMock } = vi.hoisted(() => ({ openDialogMock: vi.fn() }))

vi.mock('@tauri-apps/plugin-dialog', () => ({ open: openDialogMock }))

describe('ArtifactRootsDialog', () => {
  beforeEach(() => {
    openDialogMock.mockReset()
  })

  it('adds, edits, disables, and removes scan root inputs before saving', async () => {
    const user = userEvent.setup()
    const onSave = vi.fn().mockResolvedValue(undefined)
    openDialogMock.mockResolvedValue('D:\\artifacts')
    render(
      <ArtifactRootsDialog
        open
        preferences={{ roots: [] }}
        copy={getArtifactCopy('zh-CN')}
        busy={false}
        desktopAvailable
        onOpenChange={vi.fn()}
        onSave={onSave}
      />,
    )

    await user.click(screen.getByRole('button', { name: '添加目录' }))
    expect(screen.getByText('D:\\artifacts')).toBeInTheDocument()
    const source = screen.getByLabelText('来源名称')
    await user.clear(source)
    await user.type(source, 'Custom Agent')
    await user.click(screen.getByLabelText('启用扫描'))
    await user.click(screen.getByRole('button', { name: '保存扫描目录' }))

    await waitFor(() => expect(onSave).toHaveBeenCalledWith([
      expect.objectContaining({
        path: 'D:\\artifacts',
        source: 'Custom Agent',
        enabled: false,
        categories: ['image', 'document', 'code', 'data', 'archive'],
      }),
    ]))

    await user.click(screen.getByRole('button', { name: '移除目录配置' }))
    expect(screen.queryByText('D:\\artifacts')).not.toBeInTheDocument()
  })

  it('disables desktop mutations in browser preview mode', () => {
    render(
      <ArtifactRootsDialog
        open
        preferences={{ roots: [] }}
        copy={getArtifactCopy('zh-CN')}
        busy={false}
        desktopAvailable={false}
        onOpenChange={vi.fn()}
        onSave={vi.fn()}
      />,
    )
    expect(screen.getByRole('button', { name: '添加目录' })).toBeDisabled()
    expect(screen.getByRole('button', { name: '保存扫描目录' })).toBeDisabled()
  })
})
