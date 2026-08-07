import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import ArtifactQuickScanPreview from './ArtifactQuickScanPreview'
import { getArtifactCopy } from '../copy'
import type { ArtifactIncrementalScanResult } from '../types'

const result: ArtifactIncrementalScanResult = {
  scanId: 'scan-1',
  scannedRootIds: ['root-1'],
  checkedEntries: 3,
  missingIds: [],
  complete: true,
  cancelled: false,
  warnings: [],
  candidates: [
    {
      kind: 'added',
      candidate: {
        scanRootId: 'root-1',
        name: 'adoptable.md',
        path: 'D:\\artifacts\\adoptable.md',
        extension: '.md',
        category: 'document',
        source: 'Codex',
        sizeBytes: 10,
        modifiedAt: '2026-01-01T00:00:00Z',
        alreadyExists: false,
        duplicate: false,
        adoptable: true,
      },
    },
    {
      kind: 'changed',
      previousSizeBytes: 5,
      previousExtension: '.txt',
      previousModifiedAt: '2025-12-31T00:00:00Z',
      candidate: {
        scanRootId: 'root-1',
        name: 'blocked.md',
        path: 'D:\\artifacts\\blocked.md',
        extension: '.md',
        category: 'document',
        source: 'Codex',
        sizeBytes: 10,
        modifiedAt: '2026-01-01T00:00:00Z',
        alreadyExists: true,
        duplicate: true,
        adoptable: false,
      },
    },
    {
      kind: 'existing',
      candidate: {
        scanRootId: 'root-1',
        name: 'existing.md',
        path: 'D:\\artifacts\\existing.md',
        extension: '.md',
        category: 'document',
        source: 'Codex',
        sizeBytes: 10,
        modifiedAt: '2026-01-01T00:00:00Z',
        alreadyExists: true,
        duplicate: false,
        adoptable: true,
      },
    },
  ],
}
const copy = getArtifactCopy('zh-CN')

describe('ArtifactQuickScanPreview', () => {
  it('disables non-adoptable and existing candidates', async () => {
    const user = userEvent.setup()
    const onSelectedIndicesChange = vi.fn()
    render(
      <ArtifactQuickScanPreview
        result={result}
        selectedIndices={[]}
        busy={false}
        copy={copy}
        onSelectedIndicesChange={onSelectedIndicesChange}
        onClose={vi.fn()}
        onAdopt={vi.fn()}
      />,
    )

    expect(screen.getByLabelText('选择 adoptable.md')).toBeEnabled()
    expect(screen.getByLabelText('选择 blocked.md')).toBeDisabled()
    expect(screen.getByLabelText('选择 existing.md')).toBeDisabled()
    expect(screen.getByText('3 项已检查 · 3 个候选 · 0 个失效')).toBeInTheDocument()
    expect(screen.getByText('5 B → 10 B')).toBeInTheDocument()
    expect(screen.getByText('.txt → .md')).toBeInTheDocument()
    expect(screen.getByText('2025-12-31T00:00:00Z → 2026-01-01T00:00:00Z')).toBeInTheDocument()

    await user.click(screen.getByRole('button', { name: '选择可采纳项' }))
    expect(onSelectedIndicesChange).toHaveBeenCalledWith([0])
  })

  it('distinguishes cancelled partial results and shows an empty state', () => {
    render(
      <ArtifactQuickScanPreview
        result={{
          ...result,
          checkedEntries: 14,
          candidates: [],
          complete: false,
          cancelled: true,
        }}
        selectedIndices={[]}
        busy={false}
        copy={copy}
        onSelectedIndicesChange={vi.fn()}
        onClose={vi.fn()}
        onAdopt={vi.fn()}
      />,
    )

    expect(screen.getByText('已取消')).toBeInTheDocument()
    expect(screen.getByText('部分结果')).toBeInTheDocument()
    expect(screen.getByText('14 项已检查 · 0 个候选 · 0 个失效')).toBeInTheDocument()
    expect(screen.getByText('没有新增、变化或已存在候选。')).toBeInTheDocument()
    expect(screen.getByRole('button', { name: '采纳所选 · 0' })).toBeDisabled()
  })

  it('filters stale unsafe indices before allowing adoption', async () => {
    const user = userEvent.setup()
    const onSelectedIndicesChange = vi.fn()
    const onAdopt = vi.fn()
    const props = {
      result,
      busy: false,
      copy,
      onSelectedIndicesChange,
      onClose: vi.fn(),
      onAdopt,
    }
    const { rerender } = render(
      <ArtifactQuickScanPreview {...props} selectedIndices={[0, 1, 2, 0, 99]} />,
    )

    expect(screen.getByRole('button', { name: '采纳所选 · 1' })).toBeEnabled()
    await user.click(screen.getByRole('button', { name: '采纳所选 · 1' }))
    expect(onSelectedIndicesChange).toHaveBeenCalledWith([0])
    expect(onAdopt).not.toHaveBeenCalled()

    rerender(<ArtifactQuickScanPreview {...props} selectedIndices={[0]} />)
    await user.click(screen.getByRole('button', { name: '采纳所选 · 1' }))
    expect(onAdopt).toHaveBeenCalledOnce()
  })
})
