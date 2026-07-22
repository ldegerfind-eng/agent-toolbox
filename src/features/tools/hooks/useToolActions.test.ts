import { describe, expect, it, vi, beforeEach } from 'vitest'
import { act, renderHook } from '@testing-library/react'
import type { Tool, CreateToolPayload, UpdateToolPayload } from '../types'

const mockAddCustomTool = vi.fn()
const mockUpdateTool = vi.fn()
const mockDeleteTool = vi.fn()
const mockInstallTool = vi.fn()
const mockLaunchTool = vi.fn()
const mockUninstallTool = vi.fn()
const mockDetectTools = vi.fn()

vi.mock('../services/toolsApi', () => ({
  addCustomTool: (...args: unknown[]) => mockAddCustomTool(...args),
  updateTool: (...args: unknown[]) => mockUpdateTool(...args),
  deleteTool: (...args: unknown[]) => mockDeleteTool(...args),
  installTool: (...args: unknown[]) => mockInstallTool(...args),
  launchTool: (...args: unknown[]) => mockLaunchTool(...args),
  uninstallTool: (...args: unknown[]) => mockUninstallTool(...args),
  detectTools: (...args: unknown[]) => mockDetectTools(...args),
}))

const mockToolAdded = vi.fn()
const mockToolUpdated = vi.fn()
const mockToolRemoved = vi.fn()
const mockLoadTools = vi.fn()

vi.mock('../stores/toolsStore', () => ({
  useToolsStore: Object.assign(
    (selector?: (s: Record<string, unknown>) => unknown) => {
      const state = {
        tools: [],
        loading: false,
        error: null,
        loadTools: mockLoadTools,
        addTool: mockToolAdded,
        removeTool: mockToolRemoved,
        updateToolInList: mockToolUpdated,
      }
      return selector ? selector(state) : state
    },
    { getState: () => ({ loadTools: mockLoadTools }) },
  ),
}))

vi.mock('sonner', () => ({
  toast: {
    success: vi.fn(),
    error: vi.fn(),
    loading: vi.fn(() => 'toast-id'),
  },
}))

vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn().mockResolvedValue(vi.fn()),
}))

function makeTool(overrides: Partial<Tool> = {}): Tool {
  return {
    id: 't1',
    name: 'Test',
    category: 'other',
    install_methods: [],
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

describe('useToolActions', () => {
  beforeEach(() => {
    vi.clearAllMocks()
    mockAddCustomTool.mockResolvedValue(makeTool({ id: 'new-tool', name: 'New' }))
    mockUpdateTool.mockResolvedValue(makeTool({ id: 't1', name: 'Updated' }))
    mockDeleteTool.mockResolvedValue(true)
    mockInstallTool.mockResolvedValue('installed')
    mockLaunchTool.mockResolvedValue(undefined)
    mockUninstallTool.mockResolvedValue(undefined)
    mockDetectTools.mockResolvedValue([])
  })

  it('add: calls api and store on success', async () => {
    const { useToolActions } = await import('./useToolActions')
    const { result } = renderHook(() => useToolActions())

    const payload: CreateToolPayload = { name: 'New' }
    await act(() => result.current.add(payload))

    expect(mockAddCustomTool).toHaveBeenCalledWith(payload)
    expect(mockToolAdded).toHaveBeenCalledWith(makeTool({ id: 'new-tool', name: 'New' }))
  })

  it('add: shows error toast on failure', async () => {
    mockAddCustomTool.mockRejectedValueOnce(new Error('fail'))
    const { useToolActions } = await import('./useToolActions')
    const { result } = renderHook(() => useToolActions())

    await expect(act(() => result.current.add({ name: 'New' }))).rejects.toThrow('fail')
  })

  it('update: calls api and store on success', async () => {
    const { useToolActions } = await import('./useToolActions')
    const { result } = renderHook(() => useToolActions())

    const payload: UpdateToolPayload = { name: 'Updated' }
    await act(() => result.current.update('t1', payload))

    expect(mockUpdateTool).toHaveBeenCalledWith('t1', payload)
    expect(mockToolUpdated).toHaveBeenCalledWith(
      expect.objectContaining({ id: 't1', name: 'Updated' }),
    )
  })

  it('update: shows error toast on failure', async () => {
    mockUpdateTool.mockRejectedValueOnce(new Error('fail'))
    const { useToolActions } = await import('./useToolActions')
    const { result } = renderHook(() => useToolActions())

    await expect(act(() => result.current.update('t1', {}))).rejects.toThrow('fail')
  })

  it('remove: calls api and store on success', async () => {
    const { useToolActions } = await import('./useToolActions')
    const { result } = renderHook(() => useToolActions())

    await act(() => result.current.remove('t1'))

    expect(mockDeleteTool).toHaveBeenCalledWith('t1')
    expect(mockToolRemoved).toHaveBeenCalledWith('t1')
  })

  it('remove: shows error toast on failure', async () => {
    mockDeleteTool.mockRejectedValueOnce(new Error('fail'))
    const { useToolActions } = await import('./useToolActions')
    const { result } = renderHook(() => useToolActions())

    await expect(act(() => result.current.remove('t1'))).rejects.toThrow('fail')
  })

  it('install: calls api and reloads tools', async () => {
    const { useToolActions } = await import('./useToolActions')
    const { result } = renderHook(() => useToolActions())

    await act(() => result.current.install('t1'))

    expect(mockInstallTool).toHaveBeenCalledWith('t1', undefined)
    expect(mockLoadTools).toHaveBeenCalled()
  })

  it('install: shows error toast on failure', async () => {
    mockInstallTool.mockRejectedValueOnce(new Error('fail'))
    const { useToolActions } = await import('./useToolActions')
    const { result } = renderHook(() => useToolActions())

    await expect(act(() => result.current.install('t1'))).rejects.toThrow('fail')
    expect(mockLoadTools).not.toHaveBeenCalled()
  })

  it('launch: calls api', async () => {
    const { useToolActions } = await import('./useToolActions')
    const { result } = renderHook(() => useToolActions())

    await act(() => result.current.launch('t1'))

    expect(mockLaunchTool).toHaveBeenCalledWith('t1')
  })

  it('uninstall: calls api and reloads tools', async () => {
    const { useToolActions } = await import('./useToolActions')
    const { result } = renderHook(() => useToolActions())

    await act(() => result.current.uninstall('t1'))

    expect(mockUninstallTool).toHaveBeenCalledWith('t1')
    expect(mockLoadTools).toHaveBeenCalled()
  })

  it('uninstall: shows error toast on failure and does not reload', async () => {
    mockUninstallTool.mockRejectedValueOnce(new Error('fail'))
    const { useToolActions } = await import('./useToolActions')
    const { toast } = await import('sonner')
    const { result } = renderHook(() => useToolActions())

    await act(() => result.current.uninstall('t1'))

    expect(toast.error).toHaveBeenCalled()
    expect(mockLoadTools).not.toHaveBeenCalled()
  })

  it('detect: calls api and reloads tools', async () => {
    const { useToolActions } = await import('./useToolActions')
    const { result } = renderHook(() => useToolActions())

    await act(() => result.current.detect())

    expect(mockDetectTools).toHaveBeenCalled()
    expect(mockLoadTools).toHaveBeenCalled()
  })
})
