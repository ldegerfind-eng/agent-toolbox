import { useCallback, useEffect, useRef, useState } from 'react'
import { listen } from '@tauri-apps/api/event'
import { cancelScan } from '../services/scanApi'

export interface ScanProgress {
  scanId: string
  domain: 'tools' | 'skills' | 'mcp' | 'artifacts'
  scanned: number
  candidates?: number
  currentPath: string
  phase: string
}

export function useScanProgress(domain: ScanProgress['domain']) {
  const activeId = useRef<string | null>(null)
  const [progress, setProgress] = useState<ScanProgress | null>(null)
  const [cancelling, setCancelling] = useState(false)

  useEffect(() => {
    let disposed = false
    let unlisten: (() => void) | undefined
    void listen<ScanProgress>('scan-progress', (event) => {
      if (event.payload.domain === domain && event.payload.scanId === activeId.current) {
        setProgress(event.payload)
      }
    }).then((dispose) => {
      if (disposed) dispose()
      else unlisten = dispose
    }).catch(() => undefined)
    return () => {
      disposed = true
      unlisten?.()
    }
  }, [domain])

  const begin = useCallback(() => {
    const id = globalThis.crypto?.randomUUID?.() ?? `${domain}-${Date.now()}-${Math.random().toString(36).slice(2)}`
    activeId.current = id
    setProgress({
      scanId: id,
      domain,
      scanned: 0,
      candidates: domain === 'artifacts' ? 0 : undefined,
      currentPath: '',
      phase: 'starting',
    })
    setCancelling(false)
    return id
  }, [domain])

  const finish = useCallback(() => {
    activeId.current = null
    setProgress(null)
    setCancelling(false)
  }, [])

  const cancel = useCallback(async () => {
    const id = activeId.current
    if (!id || cancelling) return
    setCancelling(true)
    try {
      await cancelScan(id)
    } catch {
      setCancelling(false)
    }
  }, [cancelling])

  return { progress, cancelling, begin, finish, cancel }
}
