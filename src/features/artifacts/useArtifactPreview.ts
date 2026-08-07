import { useCallback, useEffect, useRef, useState } from 'react'
import * as api from './services/artifactsApi'
import type { ArtifactPreviewUnavailableReason } from './types'

export type ArtifactPreviewTarget = {
  id: string
  modifiedAt: string
  sizeBytes: number
}

export type ArtifactPreviewState =
  | { status: 'idle' }
  | { status: 'loading'; key: string }
  | { status: 'ready'; key: string; dataUrl: string }
  | { status: 'unavailable'; key: string; reason: ArtifactPreviewUnavailableReason }
  | { status: 'failed'; key: string }

export function artifactPreviewKey(artifact: ArtifactPreviewTarget): string {
  return `${artifact.id}:${artifact.modifiedAt}:${artifact.sizeBytes}`
}

export function useArtifactPreview() {
  const requestSequence = useRef(0)
  const [state, setState] = useState<ArtifactPreviewState>({ status: 'idle' })

  const invalidate = useCallback(() => {
    requestSequence.current += 1
    setState({ status: 'idle' })
  }, [])

  const load = useCallback(async (artifact: ArtifactPreviewTarget) => {
    const sequence = ++requestSequence.current
    const key = artifactPreviewKey(artifact)
    setState({ status: 'loading', key })
    try {
      const preview = await api.getArtifactPreview(artifact.id)
      if (sequence !== requestSequence.current) return
      if (preview.kind === 'ready') {
        setState({ status: 'ready', key, dataUrl: preview.dataUrl })
        return
      }
      setState({ status: 'unavailable', key, reason: preview.reason })
    } catch {
      if (sequence === requestSequence.current) setState({ status: 'failed', key })
    }
  }, [])

  useEffect(() => () => {
    requestSequence.current += 1
  }, [])

  return { state, load, invalidate }
}