import { describe, expect, it } from 'vitest'
import { enrichTool, normalizeTools, isVisibleTool } from './toolEnrichment'
import type { Tool } from '../types'

function makeTool(overrides: Partial<Tool> = {}): Tool {
  return {
    id: 't1',
    name: 'Test',
    category: 'other',
    install_methods: [{ id: 'm1', platform: 'win32', type: 'manual', config: {} }],
    detect_paths: [],
    status: 'not_installed',
    is_preset: false,
    is_custom: true,
    tags: [],
    sort_index: 0,
    created_at: '',
    updated_at: '',
    ...overrides,
  }
}

describe('enrichTool', () => {
  it('fills metadata for a known tool', () => {
    const result = enrichTool(makeTool({ name: 'Cursor' }))
    expect(result.category).toBe('editor')
    expect(result.description).toBe('AI-first code editor with built-in AI capabilities')
    expect(result.homepage).toBe('https://cursor.com')
    expect(result.icon_value).toContain('cursor.com')
    expect(result.tags).toEqual(['AI', 'editor', 'popular'])
  })

  it('returns original tool when no metadata exists', () => {
    const tool = makeTool({ name: 'UnknownTool', description: 'My tool', tags: ['custom'] })
    const result = enrichTool(tool)
    expect(result).toBe(tool)
  })

  it('preserves existing tags over metadata tags', () => {
    const result = enrichTool(makeTool({ name: 'Cursor', tags: ['my-tag'] }))
    expect(result.tags).toEqual(['my-tag'])
  })

  it('preserves existing description over metadata', () => {
    const result = enrichTool(makeTool({ name: 'Cursor', description: 'Custom desc' }))
    expect(result.description).toBe('Custom desc')
  })

  it('uses metadata category when existing category is "other"', () => {
    const result = enrichTool(makeTool({ name: 'Cursor', category: 'other' }))
    expect(result.category).toBe('editor')
  })

  it('preserves non-other category', () => {
    const result = enrichTool(makeTool({ name: 'Cursor', category: 'terminal' }))
    expect(result.category).toBe('terminal')
  })

  it('canonicalizes Claude CLI when executable is claude.exe', () => {
    const result = enrichTool(makeTool({
      name: 'Claude',
      executable: 'claude.exe',
      category: 'other',
    }))
    expect(result.name).toBe('Claude CLI')
  })

  it('canonicalizes Claude Desktop to Claude CLI', () => {
    const result = enrichTool(makeTool({
      name: 'Claude Desktop',
      executable: 'claude.exe',
      tags: [],
    }))
    expect(result.name).toBe('Claude CLI')
  })

  it('does not canonicalize Claude when path contains Programs\\Claude', () => {
    const result = enrichTool(makeTool({
      name: 'Claude',
      executable: 'claude.exe',
      detect_paths: ['C:\\Programs\\Claude\\claude.exe'],
      install_path: 'C:\\Programs\\Claude',
    }))
    expect(result.name).toBe('Claude')
  })

  it('handles null tags gracefully', () => {
    const tool = makeTool({ name: 'Cursor', tags: undefined as unknown as string[] })
    const result = enrichTool(tool)
    expect(result.tags).toEqual(['AI', 'editor', 'popular'])
  })

  it('handles null name in canonicalization gracefully', () => {
    const tool = makeTool({ name: undefined as unknown as string })
    const result = enrichTool(tool)
    expect(result.name).toBe(tool.name)
  })
})

describe('isVisibleTool', () => {
  it('hides tools starting with .plugin', () => {
    expect(isVisibleTool(makeTool({ name: '.plugin-internal' }))).toBe(false)
  })

  it('hides tools starting with .sandbox', () => {
    expect(isVisibleTool(makeTool({ name: '.sandbox-temp' }))).toBe(false)
  })

  it('hides GUID-like named tools', () => {
    expect(isVisibleTool(makeTool({ name: '{a1b2c3d4-e5f6-7890-abcd-ef1234567890}' }))).toBe(false)
    expect(isVisibleTool(makeTool({ name: 'a1b2c3d4' }))).toBe(false)
  })

  it('hides tools with appserver.exe as executable', () => {
    expect(isVisibleTool(makeTool({ name: 'thing', executable: 'appserver.exe' }))).toBe(false)
  })

  it('hides tools with \\.plugin in install path', () => {
    expect(isVisibleTool(makeTool({
      name: 'thing',
      install_path: 'C:\\Users\\me\\.plugin\\internal',
      tags: ['test'],
      homepage: 'https://example.com',
    }))).toBe(false)
  })

  it('always shows trusted tool names', () => {
    expect(isVisibleTool(makeTool({ name: 'Cursor' }))).toBe(true)
  })

  it('hides auto-detected scan-like tools without metadata', () => {
    const scanned = makeTool({
      name: 'random-scanned-tool',
      status: 'installed',
      category: 'other',
      is_custom: false,
      is_preset: false,
      install_methods: [{ id: 'm1', platform: 'win32', type: 'manual', config: {} }],
      detect_paths: ['C:\\random\\tool.exe'],
      tags: [],
    })
    expect(isVisibleTool(scanned)).toBe(false)
  })

  it('shows custom tools even without trusted name', () => {
    expect(isVisibleTool(makeTool({ name: 'my-custom-app', is_custom: true, is_preset: false }))).toBe(true)
  })

  it('shows preset tools even without trusted name', () => {
    expect(isVisibleTool(makeTool({ name: 'my-preset', is_custom: false, is_preset: true }))).toBe(true)
  })

  it('hides unknown non-custom non-preset tools', () => {
    expect(isVisibleTool(makeTool({ name: 'unknown-noise', is_custom: false, is_preset: false }))).toBe(false)
  })

  it('shows tools with non-manual install methods even without metadata', () => {
    expect(isVisibleTool(makeTool({
      name: 'MyTool',
      status: 'installed',
      category: 'other',
      install_methods: [{ id: 'm1', platform: 'win32', type: 'winget', config: { package: 'x' } }],
      detect_paths: ['C:\\tool.exe'],
      tags: [],
    }))).toBe(true)
  })

  it('safely handles null arrays — tool is visible when not scan-like', () => {
    expect(isVisibleTool(makeTool({
      name: 'Thing',
      status: 'installed',
      category: 'other',
      install_methods: undefined as unknown as Tool['install_methods'],
      tags: undefined as unknown as string[],
      detect_paths: undefined as unknown as string[],
      install_path: undefined as unknown as string,
    }))).toBe(true)
  })

  it('hides scan-like tools with null arrays when they have detect paths', () => {
    const scanned = makeTool({
      name: 'Thing',
      status: 'installed',
      category: 'other',
      is_custom: false,
      install_methods: undefined as unknown as Tool['install_methods'],
      tags: undefined as unknown as string[],
      detect_paths: ['C:\\thing.exe'],
      install_path: undefined as unknown as string,
    })
    expect(isVisibleTool(scanned)).toBe(false)
  })
})

describe('normalizeTools', () => {
  it('deduplicates by case-insensitive name', () => {
    const tools = [makeTool({ name: 'Cursor' }), makeTool({ name: 'CURSOR', id: 't2' })]
    const result = normalizeTools(tools)
    expect(result).toHaveLength(1)
  })

  it('sorts installed tools before not-installed', () => {
    const tools = [
      makeTool({ name: 'B', status: 'not_installed' }),
      makeTool({ name: 'A', status: 'installed' }),
    ]
    const result = normalizeTools(tools)
    expect(result[0].status).toBe('installed')
    expect(result[0].name).toBe('A')
  })

  it('filters out invisible tools', () => {
    const tools = [
      makeTool({ name: '.plugin-internal' }),
      makeTool({ name: 'VisibleTool', description: 'has desc' }),
    ]
    const result = normalizeTools(tools)
    expect(result).toHaveLength(1)
    expect(result[0].name).toBe('VisibleTool')
  })

  it('enriches known tools', () => {
    const result = normalizeTools([makeTool({ name: 'Cursor' })])
    expect(result[0].category).toBe('editor')
    expect(result[0].tags).toEqual(['AI', 'editor', 'popular'])
  })

  it('handles empty input', () => {
    expect(normalizeTools([])).toEqual([])
  })

  it('scores tools with more metadata higher than bare tools', () => {
    const tools = [
      makeTool({ name: 'Bare' }),
      makeTool({ name: 'Rich', homepage: 'https://a.com', description: 'desc', icon_value: 'icon', tags: ['t'], category: 'editor' }),
    ]
    const result = normalizeTools(tools)
    expect(result[0].name).toBe('Rich')
  })
})
