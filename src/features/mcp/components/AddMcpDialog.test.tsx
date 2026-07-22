import { fireEvent, render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import AddMcpDialog from './AddMcpDialog'

describe('AddMcpDialog', () => {
  it('blocks a stdio server without a command', async () => {
    const onSubmit = vi.fn().mockResolvedValue(undefined)
    const user = userEvent.setup()

    render(<AddMcpDialog open onClose={vi.fn()} onSubmit={onSubmit} />)
    await user.type(screen.getByLabelText('名称 *'), 'filesystem')
    await user.click(screen.getByRole('button', { name: '保存' }))

    expect(await screen.findByText('Command is required for stdio servers')).toBeInTheDocument()
    expect(onSubmit).not.toHaveBeenCalled()
  })

  it('submits a valid stdio configuration as an MCP payload', async () => {
    const onSubmit = vi.fn().mockResolvedValue(undefined)
    const user = userEvent.setup()

    render(<AddMcpDialog open onClose={vi.fn()} onSubmit={onSubmit} />)
    await user.type(screen.getByLabelText('名称 *'), 'filesystem')
    await user.type(screen.getByLabelText('命令'), 'npx')
    await user.type(screen.getByLabelText('参数'), '-y @modelcontextprotocol/server-filesystem')
    fireEvent.change(screen.getByLabelText('环境变量 JSON'), { target: { value: '{"HOME":"/tmp"}' } })
    await user.click(screen.getByRole('button', { name: '保存' }))

    expect(onSubmit).toHaveBeenCalledWith(expect.objectContaining({
      name: 'filesystem',
      server_type: 'stdio',
      server_config: {
        command: 'npx',
        args: ['-y', '@modelcontextprotocol/server-filesystem'],
        env: { HOME: '/tmp' },
      },
      trusted: false,
    }))
  })
})
