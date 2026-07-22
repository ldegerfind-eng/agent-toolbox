import type { DiscoveryStatus } from './components/DiscoveryPreviewDialog'

interface DiscoveryCopy {
  selectAll: string
  clear: string
  cancel: string
  import: string
  warnings: string
  status: Record<DiscoveryStatus, string>
  tools: { title: string; description: string; empty: string; success: (count: number) => string }
  skills: { title: string; description: string; empty: string; success: (count: number) => string }
  mcp: { title: string; description: string; empty: string; success: (count: number) => string }
}

const zh: DiscoveryCopy = {
  selectAll: '全选可导入项',
  clear: '清空选择',
  cancel: '取消',
  import: '导入选中项',
  warnings: '扫描警告',
  status: {
    new: '可导入',
    update: '可更新',
    managed: '已管理',
    duplicate: '重复',
    invalid: '不可用',
  },
  tools: {
    title: '工具检测结果',
    description: '扫描只会展示发现结果。勾选后才会新增工具或更新已管理工具的安装状态。',
    empty: '没有发现新的或需要更新的工具。',
    success: (count: number) => `已导入或更新 ${count} 个工具`,
  },
  skills: {
    title: 'Skill 检测结果',
    description: '扫描只会读取配置目录。勾选后才会将 Skill 加入 Agent Toolbox 管理。',
    empty: '没有发现新的 Skill。',
    success: (count: number) => `已纳管 ${count} 个 Skill`,
  },
  mcp: {
    title: 'MCP 检测结果',
    description: '扫描只会读取本机客户端配置。勾选后才会把 MCP 服务器导入 Agent Toolbox。',
    empty: '没有发现新的 MCP 服务器。',
    success: (count: number) => `已导入 ${count} 个 MCP 服务器`,
  },
}

const en: DiscoveryCopy = {
  selectAll: 'Select all importable',
  clear: 'Clear selection',
  cancel: 'Cancel',
  import: 'Import selected',
  warnings: 'Scan warnings',
  status: {
    new: 'Importable',
    update: 'Update available',
    managed: 'Managed',
    duplicate: 'Duplicate',
    invalid: 'Unavailable',
  },
  tools: {
    title: 'Tool discovery results',
    description: 'Scanning only previews discoveries. Tools are added or updated after you select and confirm them.',
    empty: 'No new tools or status updates were discovered.',
    success: (count: number) => `Imported or updated ${count} tools`,
  },
  skills: {
    title: 'Skill discovery results',
    description: 'Scanning only reads configured folders. Skills are managed after you select and confirm them.',
    empty: 'No new Skills were discovered.',
    success: (count: number) => `Added ${count} Skills`,
  },
  mcp: {
    title: 'MCP discovery results',
    description: 'Scanning only reads local client configuration. Servers are imported after you select and confirm them.',
    empty: 'No new MCP servers were discovered.',
    success: (count: number) => `Imported ${count} MCP servers`,
  },
}

export function getDiscoveryCopy(language: string) {
  return language.toLowerCase().startsWith('zh') ? zh : en
}
