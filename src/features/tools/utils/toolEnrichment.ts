import type { Tool } from '../types'
import { getToolMetadata, TRUSTED_TOOL_NAMES } from '../constants/toolMetadata'

export function enrichTool(tool: Tool): Tool {
  const canonicalName = getCanonicalToolName(tool)
  const metadata = getToolMetadata(canonicalName)
  if (!metadata) return tool
  const tags = tool.tags ?? []
  return {
    ...tool,
    name: canonicalName,
    category: tool.category && tool.category !== 'other' ? tool.category : metadata.category,
    description: tool.description || metadata.description,
    homepage: tool.homepage || metadata.homepage,
    icon_value: tool.icon_value || metadata.icon_value,
    tags: tags.length > 0 ? tags : metadata.tags,
  }
}

function getCanonicalToolName(tool: Tool) {
  const name = (tool.name ?? '').trim().toLowerCase()
  const executable = tool.executable?.toLowerCase() ?? ''
  const pathText = [tool.install_path, ...(tool.detect_paths ?? [])].filter(Boolean).join(' ').toLowerCase()
  if ((name === 'claude' || name === 'claude desktop') && executable === 'claude.exe' && !pathText.includes('programs\\claude')) {
    return 'Claude CLI'
  }
  return tool.name
}

export function normalizeTools(tools: Tool[]) {
  const seen = new Set<string>()
  return tools
    .map(enrichTool)
    .filter(isVisibleTool)
    .sort((a, b) => scoreTool(b) - scoreTool(a))
    .filter((tool) => {
      const key = (tool.name ?? '').trim().toLowerCase()
      if (seen.has(key)) return false
      seen.add(key)
      return true
    })
}

export function isVisibleTool(tool: Tool) {
  const name = (tool.name ?? '').trim().toLowerCase()
  const executable = tool.executable?.toLowerCase() ?? ''
  const installPath = tool.install_path?.toLowerCase() ?? ''
  if (
    name.startsWith('.plugin') ||
    name.startsWith('.sandbox') ||
    looksLikeGuidName(name) ||
    executable === 'appserver.exe' ||
    installPath.includes('\\.plugin') ||
    installPath.includes('/.plugin') ||
    installPath.includes('\\.sandbox') ||
    installPath.includes('/.sandbox')
  ) {
    return false
  }

  if (TRUSTED_TOOL_NAMES.has(name)) return true

  if (tool.is_custom || tool.is_preset) return true

  return false
}

function looksLikeGuidName(name: string) {
  const trimmed = name.replace(/[{}]/g, '')
  return trimmed.length >= 8 && /^[a-f0-9-]+$/i.test(trimmed)
}

function scoreTool(tool: Tool) {
  let score = 0
  if (tool.status === 'installed') score += 10
  if (tool.homepage) score += 8
  if (tool.description) score += 6
  if (tool.icon_value) score += 4
  if ((tool.tags ?? []).length > 0) score += 2
  if (tool.category !== 'other') score += 2
  return score
}
