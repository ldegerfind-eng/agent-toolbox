import { beforeEach, describe, expect, it, vi } from 'vitest'

const { invokeMock } = vi.hoisted(() => ({ invokeMock: vi.fn() }))

vi.mock('@tauri-apps/api/core', () => ({ invoke: invokeMock }))

import {
  adoptArtifactCandidates,
  assignArtifactRootProject,
  createArtifactProject,
  deleteArtifactProject,
  getArtifacts,
  listArtifactProjects,
  refreshArtifactHealth,
  saveArtifactPreferences,
  scanArtifacts,
  scanArtifactsIncremental,
  adoptArtifactChanges,
  updateArtifactProject,
  updateArtifactMetadata,
  getArtifactPreview,
} from './artifactsApi'
import type { ArtifactCandidate, ArtifactChangeCandidate, ArtifactListQuery, ArtifactScanRootInput } from '../types'

describe('artifact service contract', () => {
  beforeEach(() => invokeMock.mockReset())

  it('passes saved root ids rather than arbitrary root paths to scans', async () => {
    invokeMock.mockResolvedValue({ candidates: [] })
    await scanArtifacts('scan-1', ['root-1'])
    expect(invokeMock).toHaveBeenCalledWith('scan_artifacts', {
      request: { scanId: 'scan-1', rootIds: ['root-1'] },
    })
  })

  it('sends root inputs and list queries with camel-case contract fields', async () => {
    invokeMock.mockResolvedValue({ roots: [] })
    const roots: ArtifactScanRootInput[] = [{
      path: 'D:\\artifacts',
      source: 'Codex',
      enabled: true,
      categories: ['image'],
    }]
    await saveArtifactPreferences(roots)
    expect(invokeMock).toHaveBeenCalledWith('save_artifact_preferences', { roots })

    const query: ArtifactListQuery = {
      page: 1,
      pageSize: 50,
      categories: [],
      sources: [],
      statuses: [],
      sortBy: 'created_at',
      sortDirection: 'desc',
    }
    await getArtifacts(query)
    expect(invokeMock).toHaveBeenCalledWith('get_artifacts', { query })
  })

  it('keeps candidate preview and user selection in one adoption request', async () => {
    invokeMock.mockResolvedValue([])
    const candidate = {
      scanRootId: 'root-1',
      name: 'result.md',
      path: 'D:\\artifacts\\result.md',
      extension: '.md',
      category: 'document',
      source: 'Codex',
      sizeBytes: 10,
      modifiedAt: '2026-01-01T00:00:00Z',
      alreadyExists: false,
      duplicate: false,
      adoptable: true,
    } satisfies ArtifactCandidate
    await adoptArtifactCandidates([candidate], [0])
    expect(invokeMock).toHaveBeenCalledWith('adopt_artifact_candidates', {
      request: { candidates: [candidate], selectedIndices: [0] },
    })

    await refreshArtifactHealth(['artifact-1'])
    expect(invokeMock).toHaveBeenCalledWith('refresh_artifact_health', {
      request: { ids: ['artifact-1'] },
    })
  })

  it('uses ids and previewed changes for V2 metadata, incremental adoption, and image preview', async () => {
    invokeMock.mockResolvedValue({})
    await updateArtifactMetadata('artifact-1', {
      projectId: 'project-1',
      tags: ['review'],
      note: 'ready',
      isFavorite: true,
    })
    expect(invokeMock).toHaveBeenCalledWith('update_artifact_metadata', {
      request: {
        id: 'artifact-1',
        projectId: 'project-1',
        tags: ['review'],
        note: 'ready',
        isFavorite: true,
      },
    })
    await scanArtifactsIncremental('scan-2', ['root-1'])
    expect(invokeMock).toHaveBeenCalledWith('scan_artifacts_incremental', {
      request: { scanId: 'scan-2', rootIds: ['root-1'] },
    })
    const change = {
      kind: 'changed',
      artifactId: 'artifact-1',
      candidate: {
        scanRootId: 'root-1',
        name: 'result.md',
        path: 'D:\\artifacts\\result.md',
        extension: '.md',
        category: 'document',
        source: 'Codex',
        sizeBytes: 11,
        modifiedAt: '2026-01-02T00:00:00Z',
        alreadyExists: true,
        duplicate: false,
        adoptable: true,
      },
    } satisfies ArtifactChangeCandidate
    await adoptArtifactChanges([change], [0])
    expect(invokeMock).toHaveBeenCalledWith('adopt_artifact_changes', {
      request: { candidates: [change], selectedIndices: [0] },
    })
    await getArtifactPreview('artifact-1')
    expect(invokeMock).toHaveBeenCalledWith('get_artifact_preview', { id: 'artifact-1' })
  })

  it('keeps project CRUD and root assignment behind V2 command contracts', async () => {
    invokeMock.mockResolvedValue({})
    const input = {
      name: 'Release notes',
      description: 'Workspace',
      color: '#336699',
    }
    await listArtifactProjects('release')
    expect(invokeMock).toHaveBeenCalledWith('list_artifact_projects', {
      query: { page: 1, pageSize: 200, search: 'release' },
    })
    await createArtifactProject(input)
    expect(invokeMock).toHaveBeenCalledWith('create_artifact_project', { input })
    await updateArtifactProject('project-1', input)
    expect(invokeMock).toHaveBeenCalledWith('update_artifact_project', {
      request: { id: 'project-1', input },
    })
    await assignArtifactRootProject('root-1', 'project-1')
    expect(invokeMock).toHaveBeenCalledWith('assign_artifact_root_project', {
      request: { rootId: 'root-1', projectId: 'project-1' },
    })
    await assignArtifactRootProject('root-1')
    expect(invokeMock).toHaveBeenCalledWith('assign_artifact_root_project', {
      request: { rootId: 'root-1', projectId: null },
    })
    await deleteArtifactProject('project-1')
    expect(invokeMock).toHaveBeenCalledWith('delete_artifact_project', { id: 'project-1' })
  })
})
