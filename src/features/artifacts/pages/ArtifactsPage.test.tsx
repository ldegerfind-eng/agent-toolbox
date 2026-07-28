import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import ArtifactsPage from './ArtifactsPage'
import { useArtifactsStore } from '../stores/artifactsStore'
import type { Artifact, ArtifactPreferences } from '../types'

const {
  adoptMock,
  beginMock,
  finishMock,
  getPreferencesMock,
  getArtifactsMock,
  refreshMock,
  removeMock,
  revealMock,
  scanMock,
} = vi.hoisted(() => ({
  adoptMock: vi.fn(),
  beginMock: vi.fn(() => 'scan-1'),
  finishMock: vi.fn(),
  getPreferencesMock: vi.fn(),
  getArtifactsMock: vi.fn(),
  refreshMock: vi.fn(),
  removeMock: vi.fn(),
  revealMock: vi.fn(),
  scanMock: vi.fn(),
}))

vi.mock('../services/artifactsApi', () => ({
  getArtifactPreferences: getPreferencesMock,
  saveArtifactPreferences: vi.fn(),
  getArtifacts: getArtifactsMock,
  scanArtifacts: scanMock,
  adoptArtifactCandidates: adoptMock,
  removeArtifact: removeMock,
  refreshArtifactHealth: refreshMock,
  revealArtifact: revealMock,
  openArtifact: vi.fn(),
}))
vi.mock('@/features/discovery/hooks/useScanProgress', () => ({
  useScanProgress: () => ({
    progress: null,
    cancelling: false,
    begin: beginMock,
    finish: finishMock,
    cancel: vi.fn(),
  }),
}))
vi.mock('@/features/discovery/components/ScanProgressDialog', () => ({ default: () => null }))
vi.mock('../components/ArtifactRootsDialog', () => ({ default: () => null }))

const preferences: ArtifactPreferences = {
  roots: [{
    id: 'root-1',
    path: 'D:\\artifacts',
    source: 'Codex',
    enabled: true,
    categories: ['image', 'document', 'code', 'data', 'archive'],
    createdAt: '2026-01-01T00:00:00Z',
    updatedAt: '2026-01-01T00:00:00Z',
  }],
}

const artifact: Artifact = {
  id: 'artifact-1',
  name: 'result.md',
  path: 'D:\\artifacts\\result.md',
  extension: '.md',
  category: 'document',
  source: 'Codex',
  sourceRootId: 'root-1',
  sizeBytes: 20,
  modifiedAt: '2026-01-01T00:00:00Z',
  status: 'missing',
  createdAt: '2026-01-01T00:00:00Z',
  updatedAt: '2026-01-01T00:00:00Z',
}

function setDesktop(available: boolean) {
  if (available) {
    Object.defineProperty(window, '__TAURI_INTERNALS__', { value: {}, configurable: true })
  } else {
    delete (window as typeof window & { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__
  }
}

describe('ArtifactsPage', () => {
  beforeEach(() => {
    vi.clearAllMocks()
    useArtifactsStore.setState({
      artifacts: [],
      total: 0,
      sources: [],
      query: {
        page: 1,
        pageSize: 50,
        categories: [],
        sources: [],
        statuses: [],
        sortBy: 'created_at',
        sortDirection: 'desc',
      },
      loading: false,
      error: null,
    })
    getPreferencesMock.mockResolvedValue(preferences)
    getArtifactsMock.mockResolvedValue({ items: [artifact], total: 1, page: 1, pageSize: 50, sources: ['Codex'] })
    refreshMock.mockResolvedValue([artifact])
    removeMock.mockResolvedValue(true)
    adoptMock.mockResolvedValue([])
    setDesktop(true)
  })

  it('renders file status, filters, and a removal warning that protects the original file', async () => {
    const user = userEvent.setup()
    render(<ArtifactsPage />)
    expect(await screen.findByText('result.md')).toBeInTheDocument()
    expect(screen.getAllByText('文件不存在')).toHaveLength(2)

    await user.selectOptions(screen.getByLabelText('全部类型'), 'document')
    await waitFor(() => expect(getArtifactsMock).toHaveBeenLastCalledWith(expect.objectContaining({
      categories: ['document'],
    })))
    await user.type(screen.getByPlaceholderText('按文件名搜索…'), 'result')
    await user.selectOptions(screen.getByLabelText('最近加入'), 'name')
    await waitFor(() => expect(getArtifactsMock).toHaveBeenLastCalledWith(expect.objectContaining({
      search: 'result',
      sortBy: 'name',
    })))

    await user.click(screen.getByRole('button', { name: '移除记录' }))
    expect(screen.getByText(/不会删除、移动或修改原始文件/)).toBeInTheDocument()
  })

  it('scans, reports partial results, and adopts the explicit selection', async () => {
    const user = userEvent.setup()
    const candidate = {
      scanRootId: 'root-1',
      name: 'new.md',
      path: 'D:\\artifacts\\new.md',
      extension: '.md',
      category: 'document' as const,
      source: 'Codex',
      sizeBytes: 10,
      modifiedAt: '2026-01-01T00:00:00Z',
      alreadyExists: false,
      duplicate: false,
      adoptable: true,
    }
    scanMock.mockResolvedValue({
      scanId: 'scan-1',
      scannedRootIds: ['root-1'],
      checkedEntries: 100_000,
      candidates: [candidate],
      complete: false,
      cancelled: false,
      warnings: [{ code: 'entry_limit', message: 'Reached scan limit' }],
    })
    adoptMock.mockResolvedValue([{ ...artifact, ...candidate, id: 'artifact-2', sourceRootId: 'root-1', status: 'healthy' }])
    render(<ArtifactsPage />)

    await screen.findByText('result.md')
    await user.click(screen.getByRole('button', { name: '开始扫描' }))
    expect(await screen.findByText('Reached scan limit')).toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: /采纳所选/ }))
    await waitFor(() => expect(adoptMock).toHaveBeenCalledWith([candidate], [0]))
    expect(finishMock).toHaveBeenCalled()
  })

  it('copies paths, reveals healthy files, and explains browser-only limitations', async () => {
    const user = userEvent.setup()
    const writeText = vi.fn().mockResolvedValue(undefined)
    Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true })
    getArtifactsMock.mockResolvedValue({ items: [{ ...artifact, status: 'healthy' }], total: 1, page: 1, pageSize: 50, sources: ['Codex'] })
    const { unmount } = render(<ArtifactsPage />)
    await screen.findByText('result.md')
    await user.click(screen.getByRole('button', { name: '复制路径' }))
    expect(writeText).toHaveBeenCalledWith(artifact.path)
    await user.click(screen.getByRole('button', { name: '在文件管理器中显示' }))
    expect(revealMock).toHaveBeenCalledWith('artifact-1')

    unmount()
    setDesktop(false)
    useArtifactsStore.setState({ artifacts: [], total: 0 })
    getPreferencesMock.mockResolvedValue({ roots: [] })
    getArtifactsMock.mockResolvedValue({ items: [], total: 0, page: 1, pageSize: 50, sources: [] })
    render(<ArtifactsPage />)
    expect(await screen.findByText(/当前是浏览器预览模式/)).toBeInTheDocument()
  })
})
