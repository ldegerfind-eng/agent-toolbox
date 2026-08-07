import { LoaderCircle } from 'lucide-react'
import { Button } from '@/components/ui/button'
import type { ScanProgress } from '@/features/discovery/hooks/useScanProgress'

interface WorkspaceScanProgressProps {
  scanning: boolean
  progress: ScanProgress | null
  cancelling: boolean
  onCancel: () => void
}

export function WorkspaceScanProgress({ scanning, progress, cancelling, onCancel }: WorkspaceScanProgressProps) {
  if (!scanning) return null

  return (
    <div className="flex flex-wrap items-center gap-3 border-b border-border bg-bg-hover px-6 py-3 text-sm text-text-secondary" role="status">
      <LoaderCircle className="h-4 w-4 animate-spin text-brand-primary" />
      <span>{progress?.phase === 'project' ? '正在读取项目' : '正在扫描目录'}</span>
      <span>已检查 {progress?.scanned ?? 0}</span>
      <span>发现 {progress?.candidates ?? 0} 个 Skill</span>
      <span className="min-w-0 flex-1 truncate font-mono text-xs">{progress?.currentPath}</span>
      <Button size="sm" variant="outline" onClick={onCancel} disabled={cancelling}>{cancelling ? '正在取消…' : '取消扫描'}</Button>
    </div>
  )
}