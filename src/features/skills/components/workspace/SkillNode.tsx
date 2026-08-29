import { ChevronRight, File, FileText, Folder, FolderOpen, LoaderCircle, MapPin } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { cn } from '@/lib/utils'
import type { ProjectSkill, WorkspaceSkillPackageEntry, WorkspaceSkillPackageListing } from '../../types/workspace'

interface SkillNodeProps {
  skill: ProjectSkill
  selected: boolean
  selectedFilePath?: string
  expanded: boolean
  onToggle: (skill: ProjectSkill) => void
  onSelect: (skill: ProjectSkill) => void
  onSelectFile: (skill: ProjectSkill, path: string) => void
  onReveal: (skill: ProjectSkill) => void
  listing?: WorkspaceSkillPackageListing
  loadingPackage: boolean
}

export function SkillNode({ skill, selected, selectedFilePath, expanded, onToggle, onSelect, onSelectFile, onReveal, listing, loadingPackage }: SkillNodeProps) {
  return (
    <div>
      <div className={cn('flex w-full items-center rounded-md transition-colors duration-200 hover:bg-bg-hover', selected && 'bg-brand-primary/10 text-brand-primary')}>
        <button type="button" className="flex h-9 w-7 shrink-0 cursor-pointer items-center justify-center rounded-md focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-brand-primary" aria-label={`${expanded ? '收起' : '展开'} Skill 目录 ${skill.skillFolderName}`} aria-expanded={expanded} onClick={() => onToggle(skill)}>
          <ChevronRight className={cn('h-3.5 w-3.5 transition-transform', expanded && 'rotate-90')} />
        </button>
        <button type="button" className="flex min-w-0 flex-1 items-center gap-2 rounded-md px-1 py-2 text-left focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-brand-primary" aria-label={`选择 Skill ${skill.skillFolderName}`} aria-pressed={selected} onClick={() => onSelect(skill)}>
          {expanded ? <FolderOpen className="h-4 w-4 shrink-0 text-status-success" /> : <Folder className="h-4 w-4 shrink-0 text-status-success" />}
          <span className="min-w-0 flex-1 truncate font-mono text-sm font-medium">{skill.skillFolderName}</span>
          {skill.skillDisplayName !== skill.skillFolderName && <span className="max-w-40 truncate text-xs text-text-muted">{skill.skillDisplayName}</span>}
        </button>
        <Button type="button" variant="ghost" size="icon" className="shrink-0" title={`定位 ${skill.skillFolderName}`} aria-label={`定位 Skill ${skill.skillFolderName}`} onClick={() => onReveal(skill)}>
          <MapPin className="h-4 w-4" />
        </Button>
      </div>
      {expanded && <div className="ml-7 border-l border-border pl-2"><SkillPackageContents skill={skill} listing={listing} loading={loadingPackage} selectedFilePath={selectedFilePath} onSelectFile={onSelectFile} /></div>}
    </div>
  )
}

interface PackageTreeNode extends WorkspaceSkillPackageEntry {
  name: string
  children: PackageTreeNode[]
}

export function SkillPackageContents({ skill, listing, loading, selectedFilePath, onSelectFile }: {
  skill: ProjectSkill
  listing?: WorkspaceSkillPackageListing
  loading: boolean
  selectedFilePath?: string
  onSelectFile: (skill: ProjectSkill, path: string) => void
}) {
  if (loading && !listing) return <div className="flex items-center gap-2 px-2 py-2 text-xs text-text-muted"><LoaderCircle className="h-3.5 w-3.5 animate-spin" />正在读取目录…</div>
  if (!listing) return <p className="px-2 py-2 text-xs text-text-muted">展开后读取真实目录内容</p>
  const nodes = buildPackageTree(listing.entries)
  return <div className="py-1">
    {nodes.length === 0 ? <p className="px-2 py-2 text-xs text-text-muted">目录中没有可显示的文件</p> : nodes.map((node) => <PackageNode key={node.path} node={node} skill={skill} selectedFilePath={selectedFilePath} onSelectFile={onSelectFile} />)}
    {!listing.complete && <p className="px-2 py-1 text-xs text-status-warning">目录内容达到展示限制，仅显示部分条目。</p>}
  </div>
}

function PackageNode({ node, skill, selectedFilePath, onSelectFile }: {
  node: PackageTreeNode
  skill: ProjectSkill
  selectedFilePath?: string
  onSelectFile: (skill: ProjectSkill, path: string) => void
}) {
  if (node.isDir) {
    return <details className="group">
      <summary className="flex cursor-pointer list-none items-center gap-2 rounded-md px-2 py-1.5 text-sm text-text-secondary hover:bg-bg-hover [&::-webkit-details-marker]:hidden">
        <ChevronRight className="h-3.5 w-3.5 shrink-0 transition-transform group-open:rotate-90" />
        <Folder className="h-4 w-4 shrink-0 text-status-warning" />
        <span className="min-w-0 truncate font-mono">{node.name}</span>
      </summary>
      <div className="ml-4 border-l border-border pl-2">{node.children.map((child) => <PackageNode key={child.path} node={child} skill={skill} selectedFilePath={selectedFilePath} onSelectFile={onSelectFile} />)}</div>
    </details>
  }
  const selected = selectedFilePath === node.path
  return <button
    type="button"
    disabled={!node.previewable}
    title={node.previewable ? `预览 ${node.path}` : `${node.path} 不是可预览文本文件`}
    aria-label={node.previewable ? `预览文件 ${node.path}` : `文件 ${node.path}`}
    onClick={() => onSelectFile(skill, node.path)}
    className={cn('flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-left text-sm text-text-secondary hover:bg-bg-hover', selected && 'bg-brand-primary/10 text-brand-primary', !node.previewable && 'cursor-default opacity-60 hover:bg-transparent')}
  >
    {node.previewable ? <FileText className="h-4 w-4 shrink-0 text-text-muted" /> : <File className="h-4 w-4 shrink-0 text-text-muted" />}
    <span className="min-w-0 truncate font-mono">{node.name}</span>
  </button>
}

function buildPackageTree(entries: WorkspaceSkillPackageEntry[]): PackageTreeNode[] {
  const roots = new Map<string, MutablePackageTreeNode>()
  for (const entry of entries) {
    const segments = entry.path.split('/').filter(Boolean)
    let level = roots
    let accumulated = ''
    for (const [index, segment] of segments.entries()) {
      accumulated = accumulated ? `${accumulated}/${segment}` : segment
      const existing = level.get(segment)
      const last = index === segments.length - 1
      const node = existing ?? {
        name: segment,
        path: accumulated,
        isDir: !last || entry.isDir,
        previewable: last ? entry.previewable : false,
        children: new Map<string, MutablePackageTreeNode>(),
      }
      if (last) {
        node.isDir = entry.isDir
        node.previewable = entry.previewable
      }
      level.set(segment, node)
      level = node.children
    }
  }
  return finalizePackageNodes(roots)
}

interface MutablePackageTreeNode extends Omit<PackageTreeNode, 'children'> {
  children: Map<string, MutablePackageTreeNode>
}

function finalizePackageNodes(nodes: Map<string, MutablePackageTreeNode>): PackageTreeNode[] {
  return Array.from(nodes.values())
    .map((node) => ({ ...node, children: finalizePackageNodes(node.children) }))
    .sort((left, right) => Number(right.isDir) - Number(left.isDir) || left.name.localeCompare(right.name))
}
