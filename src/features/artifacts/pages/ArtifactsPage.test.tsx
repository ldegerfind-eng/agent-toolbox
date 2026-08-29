import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import i18n from '@/i18n'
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
  listProjectsMock,
  createProjectMock,
  updateProjectMock,
  deleteProjectMock,
  updateMetadataMock,
  incrementalScanMock,
  adoptChangesMock,
  previewMock,
  openMock,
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
  listProjectsMock: vi.fn(),
  createProjectMock: vi.fn(),
  updateProjectMock: vi.fn(),
  deleteProjectMock: vi.fn(),
  updateMetadataMock: vi.fn(),
  incrementalScanMock: vi.fn(),
  adoptChangesMock: vi.fn(),
  previewMock: vi.fn(),
  openMock: vi.fn(),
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
  openArtifact: openMock,
  listArtifactProjects: listProjectsMock,
  createArtifactProject: createProjectMock,
  updateArtifactProject: updateProjectMock,
  deleteArtifactProject: deleteProjectMock,
  updateArtifactMetadata: updateMetadataMock,
  scanArtifactsIncremental: incrementalScanMock,
  adoptArtifactChanges: adoptChangesMock,
  getArtifactPreview: previewMock,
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
    projectId: 'project-1',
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
  beforeEach(async () => {
    await i18n.changeLanguage('zh-CN')
    vi.clearAllMocks()
    useArtifactsStore.setState({
      artifacts: [],
      total: 0,
      sources: [],
      projects: [],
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
    listProjectsMock.mockResolvedValue({ items: [{ id: 'project-1', name: 'Website', description: '', color: '#123ABC', rootCount: 1, artifactCount: 1, createdAt: '2026-01-01T00:00:00Z', updatedAt: '2026-01-01T00:00:00Z' }], total: 1, page: 1, pageSize: 200 })
    createProjectMock.mockResolvedValue({ id: 'project-2', name: 'New project' })
    updateProjectMock.mockResolvedValue({ id: 'project-1', name: 'Website refreshed' })
    deleteProjectMock.mockResolvedValue(true)
    updateMetadataMock.mockImplementation(async (_id, metadata) => ({ ...artifact, ...metadata }))
    adoptChangesMock.mockResolvedValue([])
    openMock.mockResolvedValue(undefined)
    previewMock.mockResolvedValue({ kind: 'ready', artifactId: 'artifact-1', mimeType: 'image/png', dataUrl: 'data:image/png;base64,AA==' })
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

  it('renders artifact types, table headers, and pagination in English', async () => {
    await i18n.changeLanguage('en-US')
    getArtifactsMock.mockResolvedValue({ items: [artifact], total: 51, page: 1, pageSize: 50, sources: ['Codex'] })

    render(<ArtifactsPage />)

    expect(await screen.findByText('result.md')).toBeInTheDocument()
    expect(screen.getAllByText('Document')).toHaveLength(2)
    expect(screen.getByText('Artifact')).toBeInTheDocument()
    expect(screen.getByText('Type')).toBeInTheDocument()
    expect(screen.getByText('Actions')).toBeInTheDocument()
    expect(screen.getByRole('navigation', { name: 'Pagination' })).toBeInTheDocument()
  })

  it('removes a missing record from the list after checking file status', async () => {
    const user = userEvent.setup()
    let items: Artifact[] = [artifact]
    getArtifactsMock.mockImplementation(async () => ({
      items,
      total: items.length,
      page: 1,
      pageSize: 50,
      sources: ['Codex'],
    }))
    refreshMock.mockImplementation(async () => {
      items = []
      return [artifact]
    })
    render(<ArtifactsPage />)

    expect(await screen.findByText('result.md')).toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: '检查文件状态' }))

    await waitFor(() => expect(screen.queryByText('result.md')).not.toBeInTheDocument())
    expect(screen.getByRole('heading', { name: '还没有已采纳的产物' })).toBeInTheDocument()
  })

  it('removes missing records after a complete quick rescan', async () => {
    const user = userEvent.setup()
    let items: Artifact[] = [artifact]
    getArtifactsMock.mockImplementation(async () => ({
      items,
      total: items.length,
      page: 1,
      pageSize: 50,
      sources: ['Codex'],
    }))
    incrementalScanMock.mockImplementation(async () => {
      items = []
      return {
        scanId: 'scan-1',
        scannedRootIds: ['root-1'],
        checkedEntries: 1,
        candidates: [],
        missingIds: ['artifact-1'],
        complete: true,
        cancelled: false,
        warnings: [],
      }
    })
    render(<ArtifactsPage />)

    expect(await screen.findByText('result.md')).toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: '快速重新扫描' }))

    await waitFor(() => expect(screen.queryByText('result.md')).not.toBeInTheDocument())
    expect(incrementalScanMock).toHaveBeenCalledWith('scan-1', ['root-1'])
    expect(screen.getByText('1 项已检查 · 0 个候选 · 1 个失效')).toBeInTheDocument()
  })

  it('uses content-width breakpoints for a complete artifact list', async () => {
    render(<ArtifactsPage />)

    const name = await screen.findByText('result.md')
    const list = screen.getByText('操作').closest('section')
    const workspace = list?.closest('.artifact-workspace')
    expect(name.closest('article')).toHaveClass('artifact-row')
    expect(list).toHaveClass('artifact-list')
    expect(workspace?.parentElement).toHaveClass('artifact-workspace-container')
    expect(workspace).not.toHaveClass('xl:grid-cols-[240px_minmax(0,1fr)]')
  })

  it('uses an explicit in-app preview action for image artifacts without opening the file', async () => {
    const user = userEvent.setup()
    getArtifactsMock.mockResolvedValue({
      items: [{
        ...artifact,
        id: 'image-1',
        name: 'preview.png',
        extension: '.png',
        category: 'image',
        status: 'healthy',
      }],
      total: 1,
      page: 1,
      pageSize: 50,
      sources: ['Codex'],
    })
    previewMock.mockResolvedValue({ kind: 'ready', artifactId: 'image-1', mimeType: 'image/png', dataUrl: 'data:image/png;base64,AA==' })
    render(<ArtifactsPage />)

    await screen.findByText('preview.png')
    await user.click(screen.getByRole('button', { name: '预览图片' }))
    await waitFor(() => expect(previewMock).toHaveBeenCalledWith('image-1'))
    expect(screen.getByRole('img', { name: 'preview.png' })).toBeInTheDocument()
    expect(openMock).not.toHaveBeenCalled()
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

  it('switches projects, edits local metadata, and previews incremental changes before adoption', async () => {
    const user = userEvent.setup()
    incrementalScanMock.mockResolvedValue({
      scanId: 'scan-1',
      scannedRootIds: ['root-1'],
      checkedEntries: 2,
      candidates: [{
        kind: 'added',
        candidate: {
          scanRootId: 'root-1',
          name: 'new.md',
          path: 'D:\\artifacts\\new.md',
          extension: '.md',
          category: 'document',
          source: 'Codex',
          sizeBytes: 4,
          modifiedAt: '2026-01-02T00:00:00Z',
          alreadyExists: false,
          duplicate: false,
          adoptable: true,
        },
      }],
      missingIds: [],
      complete: true,
      cancelled: false,
      warnings: [],
    })
    render(<ArtifactsPage />)
    await screen.findByText('result.md')
    await user.click(await screen.findByRole('button', { name: 'Website' }))
    await waitFor(() => expect(getArtifactsMock).toHaveBeenLastCalledWith(expect.objectContaining({ projectId: 'project-1' })))

    await user.click(screen.getByRole('button', { name: '查看详情' }))
    await user.type(screen.getByLabelText('标签（逗号分隔，最多 12 个）'), 'review')
    await user.type(screen.getByLabelText('备注'), 'ready')
    await user.click(screen.getByRole('button', { name: '收藏' }))
    await user.click(screen.getByRole('button', { name: '保存元数据' }))
    await waitFor(() => expect(updateMetadataMock).toHaveBeenCalledWith('artifact-1', expect.objectContaining({
      tags: ['review'],
      note: 'ready',
      isFavorite: true,
    })))

    await user.click(screen.getByRole('button', { name: '取消' }))
    await user.click(screen.getByRole('button', { name: '快速重新扫描' }))
    expect(await screen.findByText('new.md')).toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: /采纳所选/ }))
    await waitFor(() => expect(adoptChangesMock).toHaveBeenCalledWith(expect.any(Array), [0]))
  })

  it('renders V2 project and metadata controls in English', async () => {
    const user = userEvent.setup()
    await i18n.changeLanguage('en-US')
    listProjectsMock.mockResolvedValue({ items: [], total: 0, page: 1, pageSize: 200 })
    render(<ArtifactsPage />)

    await screen.findByText('result.md')
    expect(screen.getByRole('heading', { name: 'Projects' })).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'All artifacts' })).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Quick rescan' })).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Create project' })).toHaveTextContent('Create project')

    await user.click(screen.getByRole('button', { name: 'Create project' }))
    expect(screen.getByRole('heading', { name: 'Create project' })).toBeInTheDocument()
    expect(screen.getByText(/never inferred from paths or file contents/)).toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: 'Cancel' }))

    await user.click(screen.getByRole('button', { name: 'View details' }))
    expect(screen.getByText(/stored only in the local database/)).toBeInTheDocument()
    expect(screen.getByLabelText('Tags (comma-separated, up to 12)')).toBeInTheDocument()
    expect(screen.getByText(/Codex · File missing/)).toBeInTheDocument()
  })

  it('derives the selected project from the persisted query state', async () => {
    useArtifactsStore.setState((state) => ({
      query: {
        ...state.query,
        projectId: 'project-1',
        unclassifiedOnly: false,
      },
    }))

    render(<ArtifactsPage />)

    expect(await screen.findByRole('button', { name: 'Website' })).toHaveAttribute('aria-pressed', 'true')
    expect(screen.getByRole('button', { name: '全部产物' })).toHaveAttribute('aria-pressed', 'false')
    await waitFor(() => expect(getArtifactsMock).toHaveBeenLastCalledWith(expect.objectContaining({
      projectId: 'project-1',
    })))
  })

  it('keeps existing records visible when no scan root is configured', async () => {
    getPreferencesMock.mockResolvedValue({ roots: [] })

    render(<ArtifactsPage />)

    expect(await screen.findByText('result.md')).toBeInTheDocument()
    expect(screen.getByRole('heading', { name: '先选择你信任的产物目录' })).toBeInTheDocument()
    expect(screen.getByRole('button', { name: '添加目录' })).toBeInTheDocument()
  })

  it('trims tag filters before querying', async () => {
    const user = userEvent.setup()
    render(<ArtifactsPage />)
    await screen.findByText('result.md')

    await user.type(screen.getByLabelText('按标签筛选'), ' review ')

    await waitFor(() => expect(getArtifactsMock).toHaveBeenLastCalledWith(expect.objectContaining({
      tags: ['review'],
    })))
  })

  it('creates a project from the visible empty-project action', async () => {
    const user = userEvent.setup()
    listProjectsMock.mockResolvedValue({ items: [], total: 0, page: 1, pageSize: 200 })
    render(<ArtifactsPage />)

    await screen.findByText('result.md')
    const createButton = screen.getByRole('button', { name: '创建项目' })
    expect(createButton).toHaveTextContent('创建项目')
    await user.click(createButton)
    await user.type(screen.getByLabelText('项目名称'), '发布项目')
    await user.type(screen.getByLabelText('描述'), '用于发布验收')
    await user.click(screen.getByRole('button', { name: '保存' }))

    await waitFor(() => expect(createProjectMock).toHaveBeenCalledWith(expect.objectContaining({
      name: '发布项目',
      description: '用于发布验收',
      color: '#64748B',
    })))
  })

  it('edits and deletes a project with an unlink-only warning', async () => {
    const user = userEvent.setup()
    render(<ArtifactsPage />)
    await screen.findByRole('button', { name: 'Website' })

    await user.click(screen.getByRole('button', { name: '编辑 Website' }))
    const nameInput = screen.getByLabelText('项目名称')
    await user.clear(nameInput)
    await user.type(nameInput, 'Website refreshed')
    await user.click(screen.getByRole('button', { name: '保存' }))
    await waitFor(() => expect(updateProjectMock).toHaveBeenCalledWith('project-1', expect.objectContaining({
      name: 'Website refreshed',
    })))

    await user.click(screen.getByRole('button', { name: '删除 Website' }))
    expect(screen.getByRole('heading', { name: '删除项目？' })).toBeInTheDocument()
    expect(screen.getByText(/不会删除、移动或修改任何原始文件/)).toBeInTheDocument()
    expect(screen.getByText('将解除 1 个扫描目录和 1 条产物记录的项目关联。')).toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: '删除项目并解除关联' }))
    await waitFor(() => expect(deleteProjectMock).toHaveBeenCalledWith('project-1'))
  })

  it('shows up-to-date counts in the delete project dialog when cached project data is stale', async () => {
    const user = userEvent.setup()
    const staleProject = { id: 'project-1', name: 'Website', description: '', color: '#123ABC', rootCount: 1, artifactCount: 0, createdAt: '2026-01-01T00:00:00Z', updatedAt: '2026-01-01T00:00:00Z' }
    const latestProject = { ...staleProject, artifactCount: 3 }
    listProjectsMock.mockReset()
    listProjectsMock.mockResolvedValueOnce({ items: [staleProject], total: 1, page: 1, pageSize: 200 })
    listProjectsMock.mockResolvedValue({ items: [latestProject], total: 1, page: 1, pageSize: 200 })

    render(<ArtifactsPage />)
    await screen.findByRole('button', { name: 'Website' })

    await user.click(screen.getByRole('button', { name: '删除 Website' }))
    expect(await screen.findByText('将解除 1 个扫描目录和 3 条产物记录的项目关联。')).toBeInTheDocument()
  })

  it('combines unclassified, category, source, status, tag, and favorite filters', async () => {
    const user = userEvent.setup()
    render(<ArtifactsPage />)
    await screen.findByText('result.md')

    await user.click(screen.getByRole('button', { name: '未归类' }))
    await user.selectOptions(screen.getByLabelText('全部类型'), 'document')
    await user.selectOptions(screen.getByLabelText('全部来源'), 'Codex')
    await user.selectOptions(screen.getByLabelText('全部状态'), 'missing')
    await user.type(screen.getByLabelText('按标签筛选'), 'review')
    await user.selectOptions(screen.getByLabelText('收藏筛选'), 'favorite')

    await waitFor(() => expect(getArtifactsMock).toHaveBeenLastCalledWith(expect.objectContaining({
      projectId: undefined,
      unclassifiedOnly: true,
      categories: ['document'],
      sources: ['Codex'],
      statuses: ['missing'],
      tags: ['review'],
      favoriteOnly: true,
    })))
  })

  it('queries recent-added, recent-modified, and invalid workspace views', async () => {
    const user = userEvent.setup()
    render(<ArtifactsPage />)
    await screen.findByText('result.md')
    const viewSelect = screen.getByLabelText('工作台视图')

    for (const view of ['recent_added', 'recent_modified', 'invalid'] as const) {
      await user.selectOptions(viewSelect, view)
      await waitFor(() => expect(getArtifactsMock).toHaveBeenLastCalledWith(expect.objectContaining({ view })))
    }
  })
})
