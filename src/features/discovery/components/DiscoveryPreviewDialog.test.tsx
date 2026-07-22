import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import DiscoveryPreviewDialog from './DiscoveryPreviewDialog'

const statusLabels = {
  new: 'Importable',
  update: 'Update available',
  managed: 'Managed',
  duplicate: 'Duplicate',
  invalid: 'Unavailable',
}

describe('DiscoveryPreviewDialog', () => {
  it('selects only importable and update candidates in bulk', async () => {
    const onSelectedKeysChange = vi.fn()
    render(
      <DiscoveryPreviewDialog
        open
        title="Discovery results"
        description="Review before importing"
        emptyText="Nothing found"
        items={[
          { key: 'new', name: 'New item', source: 'new.json', status: 'new' },
          { key: 'update', name: 'Updated item', source: 'update.json', status: 'update' },
          { key: 'managed', name: 'Managed item', source: 'managed.json', status: 'managed' },
        ]}
        selectedKeys={[]}
        statusLabels={statusLabels}
        selectAllLabel="Select all importable"
        clearLabel="Clear selection"
        cancelLabel="Cancel"
        confirmLabel="Import selected"
        warningsLabel="Scan warnings"
        onOpenChange={vi.fn()}
        onSelectedKeysChange={onSelectedKeysChange}
        onConfirm={vi.fn()}
      />,
    )

    await userEvent.click(screen.getByRole('button', { name: /select all importable/i }))
    expect(onSelectedKeysChange).toHaveBeenCalledWith(['new', 'update'])
    expect(screen.getByRole('checkbox', { name: /managed item/i })).toBeDisabled()
  })

  it('prevents confirmation when nothing is selected', () => {
    render(
      <DiscoveryPreviewDialog
        open
        title="Discovery results"
        description="Review before importing"
        emptyText="Nothing found"
        items={[]}
        selectedKeys={[]}
        statusLabels={statusLabels}
        selectAllLabel="Select all importable"
        clearLabel="Clear selection"
        cancelLabel="Cancel"
        confirmLabel="Import selected"
        warningsLabel="Scan warnings"
        onOpenChange={vi.fn()}
        onSelectedKeysChange={vi.fn()}
        onConfirm={vi.fn()}
      />,
    )

    expect(screen.getByRole('button', { name: /import selected/i })).toBeDisabled()
    expect(screen.getByText('Nothing found')).toBeInTheDocument()
  })
})
