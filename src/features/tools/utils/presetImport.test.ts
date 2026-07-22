import { describe, expect, it } from 'vitest'
import type { Tool } from '../types'
import { buildPresetImportPayload } from './presetImport'

const preset = {
  name: 'Devin',
  category: 'assistant',
  install_methods: [{ id: 'm1', platform: 'any', type: 'manual', config: {} }],
  detect_paths: [],
  status: 'not_installed',
  is_preset: true,
  is_custom: false,
  tags: ['AI'],
  sort_index: 0,
  created_at: '',
  updated_at: '',
} satisfies Tool

describe('buildPresetImportPayload', () => {
  it('loads a discovered executable into the imported preset', () => {
    const payload = buildPresetImportPayload(preset, {
      name: 'Devin',
      install_path: 'D:\\soft\\Devin',
      executable: 'Devin.exe',
      exe_path: 'D:\\soft\\Devin\\Devin.exe',
    })

    expect(payload.executable).toBe('Devin.exe')
    expect(payload.executable_path).toBe('D:\\soft\\Devin\\Devin.exe')
    expect(payload.detect_paths).toEqual(['D:\\soft\\Devin\\Devin.exe'])
  })

  it('keeps preset detection paths when no executable is discovered', () => {
    const payload = buildPresetImportPayload({
      ...preset,
      detect_paths: ['C:\\Tools\\Devin\\Devin.exe'],
    })

    expect(payload.detect_paths).toEqual(['C:\\Tools\\Devin\\Devin.exe'])
    expect(payload.executable_path).toBeUndefined()
  })
})
