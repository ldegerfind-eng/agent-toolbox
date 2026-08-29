import { useEffect, useState } from 'react'
import { ChevronRight, File, FileCode2, Folder, LoaderCircle, Save } from 'lucide-react'
import { toast } from 'sonner'
import { Button } from '@/components/ui/button'
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Textarea } from '@/components/ui/textarea'
import { cn } from '@/lib/utils'
import type { Skill, SkillPackageEntry } from '../types'
import * as api from '../services/skillsApi'

interface Props {
  skill: Skill | null
  onClose: () => void
  onSkillUpdated: (skill: Skill) => void
}

export default function SkillPackageDialog({ skill, onClose, onSkillUpdated }: Props) {
  const skillId = skill?.id
  const [entries, setEntries] = useState<SkillPackageEntry[]>([])
  const [selectedPath, setSelectedPath] = useState<string | null>(null)
  const [content, setContent] = useState('')
  const [loading, setLoading] = useState(false)
  const [saving, setSaving] = useState(false)

  useEffect(() => {
    if (!skillId) return
    setEntries([])
    setSelectedPath(null)
    setContent('')
    setLoading(true)
    void (async () => {
      try {
        const nextEntries = await api.listSkillPackageFiles(skillId)
        setEntries(nextEntries)
        const defaultFile = nextEntries.find((entry) => entry.path === 'SKILL.md' && entry.editable)
          ?? nextEntries.find((entry) => entry.editable)
        if (defaultFile) {
          setSelectedPath(defaultFile.path)
          setContent(await api.readSkillPackageFile(skillId, defaultFile.path))
        }
      } catch (error) {
        toast.error(String(error))
      } finally {
        setLoading(false)
      }
    })()
  }, [skillId])

  const selectFile = async (path: string) => {
    if (!skill) return
    setSelectedPath(path)
    setLoading(true)
    try {
      setContent(await api.readSkillPackageFile(skill.id, path))
    } catch (error) {
      toast.error(String(error))
      setSelectedPath(null)
      setContent('')
    } finally {
      setLoading(false)
    }
  }

  const save = async () => {
    if (!skill || !selectedPath) return
    setSaving(true)
    try {
      const updatedSkill = await api.writeSkillPackageFile(skill.id, selectedPath, content)
      onSkillUpdated(updatedSkill)
      toast.success(skill.source_type === 'git'
        ? `已保存 ${selectedPath}。中央检出已保存，需要同步到目标`
        : `已保存 ${selectedPath}`)
    } catch (error) {
      toast.error(String(error))
    } finally {
      setSaving(false)
    }
  }

  return (
    <Dialog open={skill !== null} onOpenChange={(open) => !open && onClose()}>
      <DialogContent
        className="flex max-h-[90vh] max-w-[96vw] min-h-[24rem] min-w-[18rem] resize flex-col overflow-auto p-0 sm:min-h-[32rem] sm:min-w-[40rem] sm:max-w-none"
        style={{ width: 'min(96vw, 1100px)', height: 'min(82vh, 780px)' }}
      >
        <DialogHeader className="border-b border-border px-6 py-4">
          <DialogTitle>{skill?.name}</DialogTitle>
          <p className="text-sm text-text-secondary">目录包内容。可编辑文本文件，二进制文件仅供查看。</p>
        </DialogHeader>
        <div className="grid min-h-0 flex-1 grid-cols-[15rem_minmax(0,1fr)]">
          <div className="min-h-0 overflow-y-auto border-r border-border p-3">
            {loading && entries.length === 0 ? (
              <div className="flex h-full items-center justify-center"><LoaderCircle className="h-5 w-5 animate-spin text-text-muted" /></div>
            ) : entries.length === 0 ? (
              <p className="p-2 text-sm text-text-muted">目录中没有可显示的文件</p>
            ) : entries.map((entry) => {
              const depth = entry.path.split('/').length - 1
              const name = entry.path.split('/').at(-1) ?? entry.path
              const selected = entry.path === selectedPath
              return (
                <button
                  key={entry.path}
                  type="button"
                  disabled={entry.is_dir || !entry.editable || loading}
                  title={entry.is_dir ? entry.path : entry.editable ? `编辑 ${entry.path}` : `${entry.path} 不是可编辑文本文件`}
                  onClick={() => void selectFile(entry.path)}
                  style={{ paddingLeft: `${depth * 14 + 8}px` }}
                  className={cn(
                    'flex w-full items-center gap-2 rounded-sm py-1.5 pr-2 text-left text-sm',
                    selected ? 'bg-brand-primary/10 text-brand-primary' : 'text-text-secondary hover:bg-bg-hover hover:text-text-primary',
                    (entry.is_dir || !entry.editable) && 'cursor-default opacity-60 hover:bg-transparent hover:text-text-secondary',
                  )}
                >
                  {entry.is_dir ? <><ChevronRight className="h-3 w-3" /><Folder className="h-4 w-4" /></> : entry.editable ? <FileCode2 className="ml-4 h-4 w-4" /> : <File className="ml-4 h-4 w-4" />}
                  <span className="min-w-0 truncate">{name}</span>
                </button>
              )
            })}
          </div>
          <div className="flex min-h-0 flex-col p-4">
            {selectedPath ? (
              <>
                <p className="mb-3 truncate font-mono text-xs text-text-muted">{selectedPath}</p>
                <Textarea value={content} onChange={(event) => setContent(event.target.value)} disabled={loading || saving} className="min-h-0 flex-1 resize-none font-mono text-sm" />
              </>
            ) : (
              <div className="flex flex-1 items-center justify-center text-sm text-text-muted">选择一个可编辑的文本文件</div>
            )}
          </div>
        </div>
        <DialogFooter className="border-t border-border px-6 py-4">
          <Button variant="outline" onClick={onClose} disabled={saving}>关闭</Button>
          <Button onClick={() => void save()} disabled={!selectedPath || loading || saving}>
            {saving ? <LoaderCircle className="mr-1 h-4 w-4 animate-spin" /> : <Save className="mr-1 h-4 w-4" />}
            保存文件
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
