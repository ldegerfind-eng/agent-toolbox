import { useState } from 'react'
import { useForm } from 'react-hook-form'
import { zodResolver } from '@hookform/resolvers/zod'
import { z } from 'zod'
import { Dialog, DialogContent, DialogHeader, DialogTitle, DialogFooter } from '@/components/ui/dialog'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Textarea } from '@/components/ui/textarea'
import { Label } from '@/components/ui/label'
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select'
import { Badge } from '@/components/ui/badge'
import { Switch } from '@/components/ui/switch'
import { ShieldCheck, X } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import type { McpServer, CreateMcpPayload } from '../types'

function isStringMapJson(value: string | undefined) {
  if (!value?.trim()) return true
  try {
    const parsed: unknown = JSON.parse(value)
    return !!parsed && !Array.isArray(parsed) && typeof parsed === 'object' && Object.values(parsed).every((entry) => typeof entry === 'string')
  } catch {
    return false
  }
}
const schema = z.object({
  name: z.string().min(1, 'Name is required'),
  description: z.string().optional(),
  server_type: z.enum(['stdio', 'http', 'sse']),
  command: z.string().optional(),
  args: z.string().optional(),
  url: z.string().optional(),
  env: z.string().optional().refine(isStringMapJson, 'Environment must be a JSON object with string values'),
  headers: z.string().optional().refine(isStringMapJson, 'Headers must be a JSON object with string values'),
  timeout: z.string().refine(
    (value) => !value || (/^\d+$/.test(value) && Number(value) >= 100 && Number(value) <= 300000),
    'Timeout must be between 100 and 300000 ms',
  ),
  notes: z.string().optional(),
  trusted: z.boolean(),
}).superRefine((data, context) => {
  if (data.server_type === 'stdio' && !data.command?.trim()) {
    context.addIssue({ code: 'custom', path: ['command'], message: 'Command is required for stdio servers' })
  }
  if (data.server_type !== 'stdio') {
    try {
      const url = new URL(data.url || '')
      if (!['http:', 'https:'].includes(url.protocol)) throw new Error()
    } catch {
      context.addIssue({ code: 'custom', path: ['url'], message: 'A valid HTTP or HTTPS URL is required' })
    }
  }
})

type FormData = z.infer<typeof schema>

interface Props {
  open: boolean
  onClose: () => void
  onSubmit: (payload: CreateMcpPayload) => Promise<void>
  editingMcp?: McpServer | null
}

export default function AddMcpDialog({ open, onClose, onSubmit, editingMcp }: Props) {
  const { t, i18n } = useTranslation()
  const [tags, setTags] = useState<string[]>(editingMcp?.tags || [])
  const [tagInput, setTagInput] = useState('')
  const [submitting, setSubmitting] = useState(false)

  const form = useForm<FormData>({
    resolver: zodResolver(schema),
    defaultValues: {
      name: editingMcp?.name || '',
      description: editingMcp?.description || '',
      server_type: editingMcp?.server_type || 'stdio',
      command: editingMcp?.server_config?.command || '',
      args: editingMcp?.server_config?.args?.join(' ') || '',
      url: editingMcp?.server_config?.url || '',
      env: editingMcp?.server_config?.env ? JSON.stringify(editingMcp.server_config.env, null, 2) : '',
      headers: editingMcp?.server_config?.headers ? JSON.stringify(editingMcp.server_config.headers, null, 2) : '',
      timeout: editingMcp?.timeout?.toString() || '',
      notes: editingMcp?.notes || '',
      trusted: editingMcp?.trusted ?? false,
    },
  })

  const handleSubmit = async (data: FormData) => {
    setSubmitting(true)
    try {
      const config: Record<string, unknown> = {}
      const parseMap = (value: string | undefined) => {
        if (!value?.trim()) return undefined
        const parsed: unknown = JSON.parse(value)
        return parsed as Record<string, string>
      }
      if (data.server_type === 'stdio') {
        config.command = data.command || ''
        config.args = data.args ? data.args.split(' ').filter(Boolean) : []
        const env = parseMap(data.env)
        if (env) config.env = env
      } else {
        config.url = data.url || ''
        const headers = parseMap(data.headers)
        if (headers) config.headers = headers
      }

      await onSubmit({
        name: data.name,
        server_type: data.server_type,
        description: data.description || undefined,
        notes: data.notes || undefined,
        server_config: config,
        timeout: data.timeout ? parseInt(data.timeout) : undefined,
        tags,
        trusted: data.trusted,
      })
      onClose()
    } finally { setSubmitting(false) }
  }

  const addTag = () => {
    const val = tagInput.trim()
    if (val && !tags.includes(val)) setTags([...tags, val])
    setTagInput('')
  }

  const serverType = form.watch('server_type')

  return (
    <Dialog open={open} onOpenChange={onClose}>
      <DialogContent className="max-w-lg">
        <DialogHeader>
          <DialogTitle>{editingMcp ? t('mcp.edit_server') : t('mcp.add_server')}</DialogTitle>
        </DialogHeader>

        <form onSubmit={form.handleSubmit(handleSubmit)} className="space-y-4">
          <div className="grid grid-cols-2 gap-3">
            <div>
              <Label htmlFor="mcp-name">{t('mcp.name')} *</Label>
              <Input id="mcp-name" {...form.register('name')} placeholder="filesystem-server" />
              {form.formState.errors.name && <p className="mt-1 text-xs text-status-error">{form.formState.errors.name.message}</p>}
            </div>
            <div>
              <Label htmlFor="mcp-type">{t('mcp.type')}</Label>
              <Select value={form.watch('server_type')} onValueChange={(v: FormData['server_type']) => form.setValue('server_type', v)}>
                <SelectTrigger id="mcp-type"><SelectValue /></SelectTrigger>
                <SelectContent>
                  <SelectItem value="stdio">{t('mcp.stdio')}</SelectItem>
                  <SelectItem value="http">{t('mcp.http')}</SelectItem>
                  <SelectItem value="sse">{t('mcp.sse')}</SelectItem>
                </SelectContent>
              </Select>
            </div>
          </div>

          <div>
            <Label htmlFor="mcp-description">{t('mcp.description')}</Label>
            <Textarea id="mcp-description" {...form.register('description')} rows={2} placeholder="Filesystem access MCP server" />
          </div>

          {serverType === 'stdio' ? (
            <>
              <div>
                <Label htmlFor="mcp-command">{t('mcp.command')}</Label>
                <Input id="mcp-command" {...form.register('command')} placeholder="npx" />
                {form.formState.errors.command && <p className="mt-1 text-xs text-status-error">{form.formState.errors.command.message}</p>}
              </div>
              <div>
                <Label htmlFor="mcp-arguments">{t('mcp.arguments')}</Label>
                <Input id="mcp-arguments" {...form.register('args')} placeholder="-y @modelcontextprotocol/server-filesystem" />
              </div>
              <div>
                <Label htmlFor="mcp-env">{t('mcp.env_json')}</Label>
                <Textarea id="mcp-env" {...form.register('env')} rows={2} placeholder={'{"HOME":"/tmp"}'} />
                {form.formState.errors.env && <p className="mt-1 text-xs text-status-error">{form.formState.errors.env.message}</p>}
              </div>
            </>
          ) : (
            <>
            <div>
              <Label htmlFor="mcp-url">{t('mcp.url')}</Label>
              <Input id="mcp-url" {...form.register('url')} placeholder="http://localhost:3000/sse" />
              {form.formState.errors.url && <p className="mt-1 text-xs text-status-error">{form.formState.errors.url.message}</p>}
            </div>
            <div>
              <Label htmlFor="mcp-headers">{t('mcp.headers_json')}</Label>
              <Textarea id="mcp-headers" {...form.register('headers')} rows={2} placeholder={'{"Authorization":"Bearer token"}'} />
              {form.formState.errors.headers && <p className="mt-1 text-xs text-status-error">{form.formState.errors.headers.message}</p>}
            </div>
            </>
          )}

          <div>
            <Label htmlFor="mcp-timeout">{t('mcp.timeout')}</Label>
            <Input id="mcp-timeout" {...form.register('timeout')} placeholder="30000" type="number" />
            {form.formState.errors.timeout && <p className="mt-1 text-xs text-status-error">{form.formState.errors.timeout.message}</p>}
          </div>

          <div className="flex items-start justify-between gap-4 rounded-lg border border-status-warning/30 bg-status-warning/10 p-3">
            <div className="min-w-0">
              <Label htmlFor="mcp-trusted" className="flex items-center gap-2">
                <ShieldCheck className="h-4 w-4 text-status-warning" />
                {i18n.language.toLowerCase().startsWith('zh') ? '允许执行与连接测试' : 'Allow execution and connection tests'}
              </Label>
              <p className="mt-1 text-xs leading-5 text-text-secondary">
                {i18n.language.toLowerCase().startsWith('zh')
                  ? '仅在确认命令、参数、环境变量、URL 和请求头可信后开启。'
                  : 'Enable only after reviewing the command, arguments, environment, URL, and headers.'}
              </p>
            </div>
            <Switch
              id="mcp-trusted"
              checked={form.watch('trusted')}
              onCheckedChange={(trusted) => form.setValue('trusted', trusted, { shouldDirty: true })}
              aria-label={i18n.language.toLowerCase().startsWith('zh') ? '信任此 MCP' : 'Trust this MCP'}
            />
          </div>

          <div>
            <Label htmlFor="mcp-tags">{t('mcp.tags')}</Label>
            <div className="flex gap-2">
              <Input id="mcp-tags" value={tagInput} onChange={(e) => setTagInput(e.target.value)} onKeyDown={(e) => { if (e.key === 'Enter') { e.preventDefault(); addTag() } }} placeholder="tools" />
              <Button type="button" variant="outline" onClick={addTag}>{t('common.add')}</Button>
            </div>
            {tags.length > 0 && (
              <div className="mt-2 flex flex-wrap gap-1">
                {tags.map((tag) => (
                  <Badge key={tag} variant="secondary" className="gap-1">
                    {tag}
                    <button type="button" onClick={() => setTags(tags.filter((t) => t !== tag))}><X className="h-3 w-3" /></button>
                  </Badge>
                ))}
              </div>
            )}
          </div>

          <DialogFooter>
            <Button type="button" variant="outline" onClick={onClose}>{t('common.cancel')}</Button>
            <Button type="submit" disabled={submitting}>{submitting ? '...' : t('common.save')}</Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  )
}
