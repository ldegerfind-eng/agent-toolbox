import { Clipboard, FileText, Folder, FolderOpen, MapPin } from 'lucide-react'
import { Button } from '@/components/ui/button'
import type { ProjectSkill } from '../../types/workspace'
import type { ExplorerDirectoryNode } from '../../utils/workspaceExplorerTree'

interface SkillDetailsPanelProps {
  skill?: ProjectSkill
  selectedFilePath?: string
  directory?: ExplorerDirectoryNode
  content: string
  loading: boolean
  error?: string
  onCopyPath: (path: string) => void
  onReveal: (skill: ProjectSkill) => void
  onOpenFile: (skill: ProjectSkill) => void
}

export function SkillDetailsPanel({ skill, selectedFilePath = 'SKILL.md', directory, content, loading, error, onCopyPath, onReveal, onOpenFile }: SkillDetailsPanelProps) {
  if (!skill && directory) {
    return (
      <aside className="flex min-h-80 flex-col rounded-lg border border-border bg-bg-base p-6" aria-label="目录详情">
        <Folder className="mb-3 h-8 w-8 text-status-warning" />
        <h2 className="break-all text-lg font-semibold text-text-primary">{directory.name}</h2>
        <p className="mt-1 text-sm text-text-muted">包含 {directory.skillCount} 个 Skill</p>
        <Button className="mt-4 self-start" size="sm" variant="outline" onClick={() => onCopyPath(directory.path)}><Clipboard className="mr-1 h-4 w-4" />复制目录路径</Button>
        <dl className="mt-5 grid gap-x-4 gap-y-2 border-t border-border pt-4 text-sm sm:grid-cols-[6rem_minmax(0,1fr)]">
          <div className="contents"><dt className="text-text-muted">目录路径</dt><dd className="min-w-0 break-all text-text-secondary">{directory.path}</dd></div>
          <div className="contents"><dt className="text-text-muted">Skill 数量</dt><dd className="text-text-secondary">{directory.skillCount}</dd></div>
        </dl>
      </aside>
    )
  }

  if (!skill) {
    return (
      <aside className="flex min-h-80 flex-col items-center justify-center rounded-lg border border-dashed border-border p-6 text-center">
        <FileText className="mb-3 h-8 w-8 text-text-muted" />
        <h2 className="font-semibold text-text-primary">选择一个 Skill</h2>
        <p className="mt-1 text-sm leading-6 text-text-muted">点击目录树中的 Skill 后，在此处预览其 `SKILL.md`，不会打开外部程序。</p>
      </aside>
    )
  }

  const rows = [
    ['真实目录名称', skill.skillFolderName],
    ['显示名称', skill.skillDisplayName],
    ['所属项目', skill.workspaceType === 'global' ? '全局 Skills' : skill.projectName],
    ['AI 工具', skill.toolName],
    ['兼容工具', skill.compatibleToolKeys.join('、') || '—'],
    ['Skill 路径', skill.skillPath],
    ['当前文件', selectedFilePath],
    ['相对项目路径', skill.relativeToProject || '—'],
    ['相对工具根路径', skill.relativeToSkillsRoot || '—'],
    ['来源 Skills 根目录', skill.skillsRoot],
  ]

  return (
    <aside className="flex min-h-0 flex-col rounded-lg border border-border bg-bg-base" aria-label="Skill 详情与预览">
      <div className="border-b border-border px-5 py-4">
        <h2 className="truncate text-lg font-semibold text-text-primary">{skill.skillFolderName}</h2>
        {skill.description && <p className="mt-1 text-sm leading-6 text-text-secondary">{skill.description}</p>}
        <div className="mt-3 flex flex-wrap gap-2">
          <Button size="sm" variant="outline" onClick={() => onCopyPath(skill.skillPath)}><Clipboard className="mr-1 h-4 w-4" />复制路径</Button>
          <Button size="sm" variant="outline" onClick={() => onReveal(skill)}><MapPin className="mr-1 h-4 w-4" />定位</Button>
          {selectedFilePath === 'SKILL.md' && <Button size="sm" variant="outline" onClick={() => onOpenFile(skill)}><FolderOpen className="mr-1 h-4 w-4" />打开 SKILL.md</Button>}
        </div>
      </div>
      <dl className="grid gap-x-4 gap-y-2 border-b border-border px-5 py-4 text-sm sm:grid-cols-[9rem_minmax(0,1fr)]">
        {rows.map(([label, value]) => (
          <div key={label} className="contents">
            <dt className="text-text-muted">{label}</dt>
            <dd className="min-w-0 break-all text-text-secondary">{value}</dd>
          </div>
        ))}
      </dl>
      <div className="min-h-0 flex-1 px-5 py-4">
        <h3 className="mb-2 text-sm font-semibold text-text-primary">{selectedFilePath} 预览</h3>
        {loading ? <p className="text-sm text-text-muted">正在读取 {selectedFilePath}…</p> : error ? <p className="text-sm text-status-error">{error}</p> : (
          <pre className="max-h-[38rem] overflow-auto whitespace-pre-wrap break-words rounded-md bg-bg-hover p-3 font-mono text-xs leading-6 text-text-secondary">{content}</pre>
        )}
      </div>
    </aside>
  )
}
