import { act, renderHook } from '@testing-library/react'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { artifactPreviewKey, useArtifactPreview } from './useArtifactPreview'

const { getArtifactPreviewMock } = vi.hoisted(() => ({
  getArtifactPreviewMock: vi.fn(),
}))

vi.mock('./services/artifactsApi', () => ({
  getArtifactPreview: getArtifactPreviewMock,
}))

const first = { id: 'image-1', modifiedAt: '2026-01-01T00:00:00Z', sizeBytes: 42 }
const second = { id: 'image-2', modifiedAt: '2026-01-02T00:00:00Z', sizeBytes: 84 }

function deferred<T>() {
  let resolve!: (value: T) => void
  const promise = new Promise<T>((next) => { resolve = next })
  return { promise, resolve }
}

describe('useArtifactPreview', () => {
  beforeEach(() => vi.clearAllMocks())

  it('maps controlled unavailable responses without parsing backend messages', async () => {
    getArtifactPreviewMock.mockResolvedValue({
      kind: 'unavailable',
      artifactId: first.id,
      reason: 'content_mismatch',
    })
    const { result } = renderHook(() => useArtifactPreview())

    await act(async () => { await result.current.load(first) })

    expect(result.current.state).toEqual({
      status: 'unavailable',
      key: artifactPreviewKey(first),
      reason: 'content_mismatch',
    })
  })

  it('keeps the most recent image when an older request resolves late', async () => {
    const firstRequest = deferred<{ kind: 'ready'; artifactId: string; mimeType: string; dataUrl: string }>()
    const secondRequest = deferred<{ kind: 'ready'; artifactId: string; mimeType: string; dataUrl: string }>()
    getArtifactPreviewMock
      .mockReturnValueOnce(firstRequest.promise)
      .mockReturnValueOnce(secondRequest.promise)
    const { result } = renderHook(() => useArtifactPreview())

    act(() => {
      void result.current.load(first)
      void result.current.load(second)
    })
    expect(result.current.state).toEqual({ status: 'loading', key: artifactPreviewKey(second) })

    await act(async () => { secondRequest.resolve({ kind: 'ready', artifactId: second.id, mimeType: 'image/png', dataUrl: 'data:image/png;base64,second' }) })
    expect(result.current.state).toEqual({ status: 'ready', key: artifactPreviewKey(second), dataUrl: 'data:image/png;base64,second' })

    await act(async () => { firstRequest.resolve({ kind: 'ready', artifactId: first.id, mimeType: 'image/png', dataUrl: 'data:image/png;base64,first' }) })
    expect(result.current.state).toEqual({ status: 'ready', key: artifactPreviewKey(second), dataUrl: 'data:image/png;base64,second' })
  })

  it('invalidates an in-flight preview when the detail closes or changes', async () => {
    const request = deferred<{ kind: 'ready'; artifactId: string; mimeType: string; dataUrl: string }>()
    getArtifactPreviewMock.mockReturnValueOnce(request.promise)
    const { result } = renderHook(() => useArtifactPreview())

    act(() => { void result.current.load(first) })
    act(() => result.current.invalidate())
    await act(async () => { request.resolve({ kind: 'ready', artifactId: first.id, mimeType: 'image/png', dataUrl: 'data:image/png;base64,stale' }) })

    expect(result.current.state).toEqual({ status: 'idle' })
  })
})