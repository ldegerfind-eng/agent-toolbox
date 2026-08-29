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

  it('binds and unbinds a scan root project before saving', async () => {
    const user = userEvent.setup()
    const onSave = vi.fn().mockResolvedValue(undefined)
    render(
      <ArtifactRootsDialog
        open
        preferences={{
          roots: [{
            id: 'root-1',
            path: 'D:\\artifacts',
            source: 'Codex',
            enabled: true,
            categories: ['document'],
            createdAt: '2026-01-01T00:00:00Z',
            updatedAt: '2026-01-01T00:00:00Z',
          }],
        }}
        projects={[{
          id: 'project-1',
          name: 'Website',
          description: '',
          color: '#123ABC',
          createdAt: '2026-01-01T00:00:00Z',
          updatedAt: '2026-01-01T00:00:00Z',
        }]}
        copy={getArtifactCopy('zh-CN')}
        busy={false}
        desktopAvailable
        onOpenChange={vi.fn()}
        onSave={onSave}
      />,
    )

    const projectSelect = screen.getByLabelText('关联项目')
    await user.selectOptions(projectSelect, 'project-1')
    await user.click(screen.getByRole('button', { name: '保存扫描目录' }))
    await waitFor(() => expect(onSave).toHaveBeenNthCalledWith(1, [
      expect.objectContaining({ id: 'root-1', projectId: 'project-1' }),
    ]))

    await user.selectOptions(projectSelect, '')
    await user.click(screen.getByRole('button', { name: '保存扫描目录' }))
    await waitFor(() => expect(onSave).toHaveBeenNthCalledWith(2, [
      expect.objectContaining({ id: 'root-1', projectId: undefined }),
    ]))
  })

  it('renders category and source presets in the selected language', () => {
    render(
      <ArtifactRootsDialog
        open
        preferences={{
          roots: [{
            id: 'root-1',
            path: 'D:\\artifacts',
            source: 'Codex',
            enabled: true,
            categories: ['image', 'document', 'code', 'data', 'archive'],
            createdAt: '2026-01-01T00:00:00Z',
            updatedAt: '2026-01-01T00:00:00Z',
          }],
        }}
        copy={getArtifactCopy('en-US')}
        busy={false}
        desktopAvailable
        onOpenChange={vi.fn()}
        onSave={vi.fn()}
      />,
    )

    expect(screen.getByText('Image')).toBeInTheDocument()
    expect(screen.getByText('Document')).toBeInTheDocument()
    expect(screen.getByText('Archive')).toBeInTheDocument()
    expect(document.querySelector('option[value="Shared"]')).toBeInTheDocument()
    expect(document.querySelector('option[value="Unknown source"]')).toBeInTheDocument()
  })
})
