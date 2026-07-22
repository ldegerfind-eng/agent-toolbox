import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import JsonImportPreviewDialog from './JsonImportPreviewDialog'

describe('JsonImportPreviewDialog', () => {
  it('previews a file and commits only selected importable indexes', async () => {
    const user = userEvent.setup()
    const preview = vi.fn().mockResolvedValue({
      items: [
        { key: '0', name: 'New item', source: 'JSON item 1', status: 'new' },
        { key: '1', name: 'Existing item', source: 'JSON item 2', status: 'duplicate' },
      ],
      warnings: [],
    })
    const commit = vi.fn().mockResolvedValue([{ id: 'new' }])
    const onImported = vi.fn()

    render(
      <JsonImportPreviewDialog
        open
        title="Import tools"
        description="Review before importing"
        emptyText="Nothing to import"
        preview={preview}
        commit={commit}
        onImported={onImported}
        onOpenChange={vi.fn()}
      />,
    )

    const file = new File(['[{"name":"New item"}]'], 'tools.json', { type: 'application/json' })
    await user.upload(screen.getByLabelText('选择文件'), file)

    expect(await screen.findByText('New item')).toBeInTheDocument()
    expect(screen.getByRole('checkbox', { name: /existing item/i })).toBeDisabled()
    await user.click(screen.getByRole('button', { name: /导入选中项 \(1\)/ }))

    expect(preview).toHaveBeenCalledWith('[{"name":"New item"}]')
    expect(commit).toHaveBeenCalledWith('[{"name":"New item"}]', [0])
    expect(onImported).toHaveBeenCalledWith([{ id: 'new' }])
  })
})
