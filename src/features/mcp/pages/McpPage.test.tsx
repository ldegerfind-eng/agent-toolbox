import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import McpPage from './McpPage'
import type { McpServer } from '../types'

const {
  loadMcpsMock,
  testMcpConnectionMock,
  previewMcpClientDeploymentMock,
  deployMcpToClientMock,
} = vi.hoisted(() => ({
  loadMcpsMock: vi.fn(),
  testMcpConnectionMock: vi.fn(),
  previewMcpClientDeploymentMock: vi.fn(),
  deployMcpToClientMock: vi.fn(),
}))

const mcp: McpServer = {
  id: 'mcp-1',
  name: 'filesystem',
  server_type: 'stdio',
  server_config: {
    command: 'node',
    args: ['server.js'],
  },
  description: 'Local filesystem server',
  timeout: 5000,
  tags: ['local'],
  sort_index: 0,
  trusted: true,
  created_at: '2026-07-28T00:00:00Z',
  updated_at: '2026-07-28T00:00:00Z',
}

vi.mock('../stores/mcpsStore', () => ({
  useMcpStore: () => ({
    mcps: [mcp],
    loading: false,
    error: null,
    loadMcps: loadMcpsMock,
    addMcp: vi.fn(),
    removeMcp: vi.fn(),
    updateMcpInList: vi.fn(),
  }),
}))

vi.mock('../services/mcpsApi', () => ({
  testMcpConnection: testMcpConnectionMock,
  previewMcpClientDeployment: previewMcpClientDeploymentMock,
  deployMcpToClient: deployMcpToClientMock,
  getMcpScanRoots: vi.fn(),
  saveMcpScanRoots: vi.fn(),
  scanMcpInventory: vi.fn(),
  adoptScannedMcps: vi.fn(),
  addMcp: vi.fn(),
  updateMcp: vi.fn(),
  deleteMcp: vi.fn(),
  exportMcps: vi.fn(),
  previewMcpImport: vi.fn(),
  importMcps: vi.fn(),
}))

vi.mock('../components/AddMcpDialog', () => ({ default: () => null }))
vi.mock('@/features/discovery/components/JsonImportPreviewDialog', () => ({ default: () => null }))
vi.mock('@/features/discovery/components/DiscoveryPreviewDialog', () => ({ default: () => null }))
vi.mock('@/features/discovery/components/ScanProgressDialog', () => ({ default: () => null }))
vi.mock('@/features/discovery/hooks/useScanProgress', () => ({
  useScanProgress: () => ({
    begin: () => 'scan-1',
    finish: vi.fn(),
    cancelling: false,
    progress: null,
    cancel: vi.fn(),
  }),
}))

describe('McpPage', () => {
  beforeEach(() => {
    vi.clearAllMocks()
  })

  it('shows protocol-level diagnostics after a successful connection test', async () => {
    const user = userEvent.setup()
    testMcpConnectionMock.mockResolvedValue({
      ok: true,
      message: 'Connected to filesystem-server 1.2.3 using MCP 2025-11-25',
      transport: 'stdio',
      protocolVersion: '2025-11-25',
      serverName: 'filesystem-server',
      serverVersion: '1.2.3',
      capabilities: ['resources', 'tools'],
      latencyMs: 42,
    })
    render(<McpPage />)

    await user.click(screen.getByTitle(/测试连接|Test connection/))

    await waitFor(() => expect(testMcpConnectionMock).toHaveBeenCalledWith('mcp-1'))
    expect(screen.getByText('Connected to filesystem-server 1.2.3 using MCP 2025-11-25')).toBeInTheDocument()
    expect(screen.getAllByText(/filesystem-server 1.2.3/)).toHaveLength(2)
    expect(screen.getByText(/42 ms/)).toBeInTheDocument()
    expect(screen.getByText('resources')).toBeInTheDocument()
    expect(screen.getByText('tools')).toBeInTheDocument()
  })

  it('requires a redacted preview before deploying to a client', async () => {
    const user = userEvent.setup()
    previewMcpClientDeploymentMock.mockResolvedValue({
      client: 'codex',
      path: 'C:\\Users\\test\\.codex\\config.toml',
      serverName: 'filesystem',
      exists: true,
      action: 'add',
      after: {
        command: 'node',
        args: ['server.js'],
        env: { API_TOKEN: '__REDACTED__' },
      },
      stateHash: 'preview-hash',
      warnings: ['Secrets are redacted'],
    })
    deployMcpToClientMock.mockResolvedValue({
      path: 'C:\\Users\\test\\.codex\\config.toml',
      backupPath: 'C:\\Users\\test\\.codex\\config.toml.backup',
      changed: true,
      message: 'Deployed filesystem to Codex',
    })
    render(<McpPage />)

    await user.click(screen.getByTitle(/部署到客户端|Deploy to client/))
    expect(screen.getByRole('button', { name: /确认部署|Confirm deployment/ })).toBeDisabled()

    await user.click(screen.getByRole('button', { name: /预览 Codex|Preview Codex/ }))
    await waitFor(() => {
      expect(previewMcpClientDeploymentMock).toHaveBeenCalledWith('mcp-1', 'codex')
    })
    expect(screen.getByText(/__REDACTED__/)).toBeInTheDocument()

    await user.click(screen.getByRole('button', { name: /确认部署|Confirm deployment/ }))
    await waitFor(() => {
      expect(deployMcpToClientMock).toHaveBeenCalledWith('mcp-1', 'codex', 'preview-hash')
    })
  })
})
