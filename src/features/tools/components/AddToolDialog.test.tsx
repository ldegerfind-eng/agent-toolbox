import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import AddToolDialog from './AddToolDialog'
import type { Tool } from '../types'

describe('AddToolDialog', () => {
  it('submits detection paths and the selected group', async () => {
    const onSubmit = vi.fn().mockResolvedValue(undefined)
    const user = userEvent.setup()
    const group = { id: 'editors', name: 'Editors', created_at: '', updated_at: '' }

    render(<AddToolDialog open onClose={vi.fn()} onSubmit={onSubmit} groups={[group]} />)
    await user.type(screen.getByLabelText('名称 *'), 'Cursor')

    await user.click(screen.getByRole('button', { name: /高级设置/ }))

    await user.click(screen.getByRole('combobox', { name: '分组' }))
    await user.click(screen.getByRole('option', { name: 'Editors' }))

    await user.click(screen.getByRole('button', { name: '保存' }))

    expect(onSubmit).toHaveBeenCalledWith(expect.objectContaining({
      name: 'Cursor',
      group_id: 'editors',
    }))
  })

  it('submits executable path and working directory fields', async () => {
    const onSubmit = vi.fn().mockResolvedValue(undefined)
    const user = userEvent.setup()

    render(<AddToolDialog open onClose={vi.fn()} onSubmit={onSubmit} />)
    await user.type(screen.getByLabelText('名称 *'), 'Local Tool')
    await user.type(screen.getByLabelText('可执行文件'), 'tool.exe')

    await user.click(screen.getByRole('button', { name: /高级设置/ }))
    await user.type(screen.getByLabelText('可执行文件路径'), ' C:\\Tools\\Local Tool\\tool.exe ')
    await user.type(screen.getByLabelText('工作目录'), ' C:\\Tools\\Local Tool ')

    await user.click(screen.getByRole('button', { name: '保存' }))

    expect(onSubmit).toHaveBeenCalledWith(expect.objectContaining({
      executable: 'tool.exe',
      executable_path: 'C:\\Tools\\Local Tool\\tool.exe',
      working_dir: 'C:\\Tools\\Local Tool',
    }))
  })

  it('resets form state when switching between edited tools', async () => {
    const onSubmit = vi.fn().mockResolvedValue(undefined)
    const firstTool = makeTool({
      id: 'first',
      name: 'First Tool',
      executable: 'first.exe',
      executable_path: 'C:\\Tools\\First\\first.exe',
      working_dir: 'C:\\Tools\\First',
      detect_paths: ['C:\\Tools\\First\\first.exe'],
      tags: ['first'],
    })
    const secondTool = makeTool({
      id: 'second',
      name: 'Second Tool',
      executable: 'second.exe',
      executable_path: 'C:\\Tools\\Second\\second.exe',
      working_dir: 'C:\\Tools\\Second',
      detect_paths: ['C:\\Tools\\Second\\second.exe'],
      tags: ['second'],
    })

    const { rerender } = render(<AddToolDialog open onClose={vi.fn()} onSubmit={onSubmit} editingTool={firstTool} />)
    expect(screen.getByLabelText('名称 *')).toHaveValue('First Tool')
    expect(screen.getByLabelText('可执行文件路径')).toHaveValue('C:\\Tools\\First\\first.exe')

    rerender(<AddToolDialog open onClose={vi.fn()} onSubmit={onSubmit} editingTool={secondTool} />)

    expect(screen.getByLabelText('名称 *')).toHaveValue('Second Tool')
    expect(screen.getByLabelText('可执行文件路径')).toHaveValue('C:\\Tools\\Second\\second.exe')
    expect(screen.getByText('second')).toBeInTheDocument()
  })
})

function makeTool(overrides: Partial<Tool>): Tool {
  return {
    id: 'tool',
    name: 'Tool',
    category: 'other',
    install_methods: [{ id: 'm1', platform: 'win32', type: 'manual', config: {} }],
    detect_paths: [],
    status: 'not_installed',
    is_preset: false,
    is_custom: true,
    tags: [],
    sort_index: 0,
    created_at: '',
    updated_at: '',
    ...overrides,
  }
}
