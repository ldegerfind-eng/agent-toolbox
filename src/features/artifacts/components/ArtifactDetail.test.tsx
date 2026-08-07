import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import ArtifactDetail from './ArtifactDetail'
import { getArtifactCopy } from '../copy'
import type { Artifact } from '../types'

const imageArtifact: Artifact = {
  id: 'image-1',
  name: 'preview.png',
  path: 'D:\\artifacts\\preview.png',
  extension: '.png',
  category: 'image',
  source: 'Codex',
  sourceRootId: 'root-1',
  sizeBytes: 42,
  modifiedAt: '2026-01-01T00:00:00Z',
  status: 'healthy',
  createdAt: '2026-01-01T00:00:00Z',
  updatedAt: '2026-01-01T00:00:00Z',
}

function renderDetail(preview: Parameters<typeof ArtifactDetail>[0]['preview'], onLoadPreview = vi.fn()) {
  render(
    <ArtifactDetail
      artifact={imageArtifact}
      projects={[]}
      copy={getArtifactCopy('zh-CN')}
      busy={false}
      preview={preview}
      desktopAvailable
      onOpenChange={vi.fn()}
      onLoadPreview={onLoadPreview}
      onOpen={vi.fn()}
      onReveal={vi.fn()}
      onSave={async () => undefined}
    />,
  )
  return onLoadPreview
}

describe('ArtifactDetail', () => {
  it('automatically loads image previews and exposes file actions', async () => {
    const onLoadPreview = renderDetail({ status: 'idle' })

    await waitFor(() => expect(onLoadPreview).toHaveBeenCalledOnce())
    expect(screen.getByRole('button', { name: '打开文件' })).toBeEnabled()
    expect(screen.getByRole('button', { name: '在文件管理器中显示' })).toBeEnabled()
  })

  it('renders a controlled image preview without invoking a system file action', () => {
    const onLoadPreview = renderDetail({
      status: 'ready',
      key: 'image-1:2026-01-01T00:00:00Z:42',
      dataUrl: 'data:image/png;base64,AA==',
    })

    expect(screen.getByRole('img', { name: 'preview.png' })).toHaveAttribute('src', 'data:image/png;base64,AA==')
    expect(onLoadPreview).not.toHaveBeenCalled()
  })

  it('keeps metadata available and offers a retry for a rejected image', async () => {
    const user = userEvent.setup()
    const onLoadPreview = renderDetail({
      status: 'unavailable',
      key: 'image-1:2026-01-01T00:00:00Z:42',
      reason: 'content_mismatch',
    })

    expect(screen.getByText('文件扩展名为图片格式，但实际内容不是有效图片。')).toBeInTheDocument()
    expect(screen.getByText('D:\\artifacts\\preview.png')).toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: '重试图片预览' }))
    expect(onLoadPreview).toHaveBeenCalledOnce()
  })
})