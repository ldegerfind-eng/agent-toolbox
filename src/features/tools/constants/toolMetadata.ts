export interface ToolMetadata {
  category: string
  description: string
  homepage: string
  icon_value?: string
  tags: string[]
}

const favicon = (domain: string) => `https://www.google.com/s2/favicons?domain=${domain}&sz=64`

export const TOOL_METADATA: Record<string, ToolMetadata> = {
  cursor: { category: 'editor', description: 'AI-first code editor with built-in AI capabilities', homepage: 'https://cursor.com', icon_value: favicon('cursor.com'), tags: ['AI', 'editor', 'popular'] },
  trae: { category: 'editor', description: 'AI-powered IDE by ByteDance', homepage: 'https://trae.ai', icon_value: favicon('trae.ai'), tags: ['AI', 'editor'] },
  'trae cn': { category: 'editor', description: 'AI-powered IDE by ByteDance', homepage: 'https://trae.cn', icon_value: favicon('trae.cn'), tags: ['AI', 'editor'] },
  'vs code': { category: 'editor', description: 'Code editor with AI extension ecosystem', homepage: 'https://code.visualstudio.com', icon_value: favicon('code.visualstudio.com'), tags: ['editor', 'popular'] },
  vscodium: { category: 'editor', description: 'Open-source build of Visual Studio Code', homepage: 'https://vscodium.com', icon_value: favicon('vscodium.com'), tags: ['editor'] },
  kiro: { category: 'editor', description: 'AI IDE for spec-driven development', homepage: 'https://kiro.dev', icon_value: favicon('kiro.dev'), tags: ['AI', 'editor'] },
  void: { category: 'editor', description: 'Open-source AI code editor', homepage: 'https://voideditor.com', icon_value: favicon('voideditor.com'), tags: ['AI', 'editor'] },
  zed: { category: 'editor', description: 'High-performance collaborative code editor', homepage: 'https://zed.dev', icon_value: favicon('zed.dev'), tags: ['editor'] },
  pearai: { category: 'editor', description: 'Open-source AI code editor', homepage: 'https://trypear.ai', icon_value: favicon('trypear.ai'), tags: ['AI', 'editor'] },
  qoder: { category: 'editor', description: 'Agentic coding platform', homepage: 'https://qoder.com', icon_value: favicon('qoder.com'), tags: ['AI', 'editor'] },
  codebuddy: { category: 'editor', description: 'AI coding assistant and development tool', homepage: 'https://codebuddy.ai', icon_value: favicon('codebuddy.ai'), tags: ['AI', 'editor'] },
  marscode: { category: 'editor', description: 'AI-powered cloud development IDE', homepage: 'https://www.marscode.com', icon_value: favicon('marscode.com'), tags: ['AI', 'editor'] },
  codegeex: { category: 'editor', description: 'AI coding assistant by THUDM', homepage: 'https://codegeex.cn', icon_value: favicon('codegeex.cn'), tags: ['AI', 'editor'] },
  'baidu comate': { category: 'editor', description: 'AI coding assistant by Baidu', homepage: 'https://comate.baidu.com', icon_value: favicon('comate.baidu.com'), tags: ['AI', 'editor'] },
  devin: { category: 'assistant', description: 'AI software engineering agent', homepage: 'https://devin.ai', icon_value: favicon('devin.ai'), tags: ['AI', 'agent'] },
  'claude desktop': { category: 'assistant', description: 'Anthropic Claude desktop application', homepage: 'https://claude.ai', icon_value: favicon('claude.ai'), tags: ['AI', 'assistant'] },
  'claude cli': { category: 'terminal', description: 'Claude Code command line coding assistant', homepage: 'https://docs.anthropic.com/en/docs/claude-code', icon_value: favicon('anthropic.com'), tags: ['AI', 'CLI'] },
  'codex cli': { category: 'terminal', description: 'OpenAI Codex command line coding agent', homepage: 'https://github.com/openai/codex', icon_value: favicon('openai.com'), tags: ['AI', 'CLI'] },
  'grok cli': { category: 'terminal', description: 'xAI Grok command line coding assistant', homepage: 'https://x.ai/grok', icon_value: favicon('x.ai'), tags: ['AI', 'CLI'] },
  'gemini cli': { category: 'terminal', description: 'Google Gemini CLI coding agent', homepage: 'https://github.com/google-gemini/gemini-cli', icon_value: favicon('google.com'), tags: ['AI', 'CLI'] },
  'qwen code': { category: 'terminal', description: 'Alibaba Qwen Code CLI coding assistant', homepage: 'https://github.com/QwenLM/qwen-code', icon_value: favicon('github.com'), tags: ['AI', 'CLI'] },
  'chatgpt desktop': { category: 'assistant', description: 'OpenAI ChatGPT desktop application', homepage: 'https://chatgpt.com', icon_value: favicon('chatgpt.com'), tags: ['AI', 'assistant'] },
  ollama: { category: 'manager', description: 'Run and manage local language models', homepage: 'https://ollama.com', icon_value: favicon('ollama.com'), tags: ['AI', 'local'] },
  'lm studio': { category: 'manager', description: 'Discover, download, and run local LLMs', homepage: 'https://lmstudio.ai', icon_value: favicon('lmstudio.ai'), tags: ['AI', 'local'] },
  warp: { category: 'terminal', description: 'Modern terminal with AI built in', homepage: 'https://warp.dev', icon_value: favicon('warp.dev'), tags: ['terminal', 'AI'] },
  tabby: { category: 'terminal', description: 'Modern terminal and SSH client', homepage: 'https://tabby.sh', icon_value: favicon('tabby.sh'), tags: ['terminal'] },
  obsidian: { category: 'other', description: 'Markdown knowledge base and note-taking app', homepage: 'https://obsidian.md', icon_value: favicon('obsidian.md'), tags: ['notes', 'knowledge'] },
  postman: { category: 'manager', description: 'API development and testing platform', homepage: 'https://postman.com', icon_value: favicon('postman.com'), tags: ['API'] },
  'docker desktop': { category: 'manager', description: 'Container development environment', homepage: 'https://docker.com', icon_value: favicon('docker.com'), tags: ['container'] },
  insomnia: { category: 'manager', description: 'API client and testing tool', homepage: 'https://insomnia.rest', icon_value: favicon('insomnia.rest'), tags: ['API'] },
  bolt: { category: 'editor', description: 'AI web app development tool', homepage: 'https://bolt.new', icon_value: favicon('bolt.new'), tags: ['AI', 'editor'] },
  'github desktop': { category: 'manager', description: 'GitHub desktop client', homepage: 'https://desktop.github.com', icon_value: favicon('desktop.github.com'), tags: ['git'] },
  figma: { category: 'manager', description: 'Collaborative design tool', homepage: 'https://figma.com', icon_value: favicon('figma.com'), tags: ['design'] },
  notion: { category: 'other', description: 'Workspace for notes, docs, and project knowledge', homepage: 'https://notion.so', icon_value: favicon('notion.so'), tags: ['notes'] },
  discord: { category: 'other', description: 'Team and community communication app', homepage: 'https://discord.com', icon_value: favicon('discord.com'), tags: ['communication'] },
  slack: { category: 'other', description: 'Team communication workspace', homepage: 'https://slack.com', icon_value: favicon('slack.com'), tags: ['communication'] },
}

export const TRUSTED_TOOL_NAMES = new Set(Object.keys(TOOL_METADATA))

const TOOL_ALIASES: Record<string, string> = {
  code: 'vs code',
  'code.exe': 'vs code',
  'visual studio code': 'vs code',
  vscode: 'vs code',
  'cursor.exe': 'cursor',
  'trae.exe': 'trae',
  'trae cn.exe': 'trae cn',
  'claude.exe': 'claude cli',
  claude: 'claude cli',
  'claude desktop.exe': 'claude desktop',
  'codex.exe': 'codex cli',
  codex: 'codex cli',
  'gemini.exe': 'gemini cli',
  gemini: 'gemini cli',
  'ollama.exe': 'ollama',
  'docker desktop.exe': 'docker desktop',
  'postman.exe': 'postman',
  'figma.exe': 'figma',
  'slack.exe': 'slack',
  'discord.exe': 'discord',
}

function normalizeToolLookupName(name: string) {
  return (name ?? '')
    .trim()
    .toLowerCase()
    .replace(/\.(exe|cmd|bat|app)$/i, '')
    .replace(/[-_]+/g, ' ')
    .replace(/\s+/g, ' ')
}

export function getToolMetadata(name: string) {
  const raw = (name ?? '').trim().toLowerCase()
  const normalized = normalizeToolLookupName(name)
  return TOOL_METADATA[raw] || TOOL_METADATA[normalized] || TOOL_METADATA[TOOL_ALIASES[raw]] || TOOL_METADATA[TOOL_ALIASES[normalized]]
}
