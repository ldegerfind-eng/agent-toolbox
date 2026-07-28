import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import ArtifactPreviewDialog from './ArtifactPreviewDialog'
import { getArtifactCopy } from '../copy'
import type { ArtifactScanResult } from '../types'

const result: ArtifactScanResult = {
  scanId: 'scan-1',
  scannedRootIds: ['root-1'],
  checkedEntries: 100_000,
  complete: false,
  cancelled: false,
  warnings: [{ code: 'entry_limit', message: 'Reached the entry limit' }],
  candidates: [
    {
      scanRootId: 'root-1',
      name: 'new.md',
      path: 'D:\\artifacts\\new.md',
      extension: '.md',
      category: 'document',
      source: 'Codex',
      sizeBytes: 20,
      modifiedAt: '2026-01-01T00:00:00Z',
      alreadyExists: false,
      duplicate: false,
      adoptable: true,
    },
    {
      scanRootId: 'root-1',
      name: 'existing.md',
      path: 'D:\\artifacts\\existing.md',
      extension: '.md',
      category: 'document',
      source: 'Codex',
      sizeBytes: 20,
      modifiedAt: '2026-01-01T00:00:00Z',
      alreadyExists: true,
      duplicate: false,
      adoptable: false,
    },
  ],
}

describe('ArtifactPreviewDialog', () => {
  it('shows partial warnings and only selects adoptable candidates', async () => {
    const user = userEvent.setup()
    const onSelectedIndicesChange = vi.fn()
    render(
      <ArtifactPreviewDialog
        result={result}
        selectedIndices={[]}
        copy={getArtifactCopy('zh-CN')}
        busy={false}
        onSelectedIndicesChange={onSelectedIndicesChange}
        onClose={vi.fn()}
        onAdopt={vi.fn()}
      />,
    )

    expect(screen.getByText('结果不完整')).toBeInTheDocument()
    expect(screen.getByText('Reached the entry limit')).toBeInTheDocument()
    expect(screen.getByLabelText('Select existing.md')).toBeDisabled()
    await user.click(screen.getByRole('button', { name: '全选可采纳项' }))
    expect(onSelectedIndicesChange).toHaveBeenCalledWith([0])
  })
})
