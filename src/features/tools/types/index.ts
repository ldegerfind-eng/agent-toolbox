export interface InstallMethod {
  id: string
  platform: string
  type: 'winget' | 'brew' | 'download' | 'extract' | 'manual'
  config: Record<string, unknown>
}

export interface Tool {
  id: string
  name: string
  description?: string
  category: string
  icon_type?: string
  icon_value?: string
  homepage?: string
  install_methods: InstallMethod[]
  detect_paths: string[]
  executable?: string
  executable_path?: string
  launch_args?: string[]
  working_dir?: string
  status: 'not_installed' | 'installed' | 'installing' | 'error'
  installed_version?: string
  install_path?: string
  install_method_used?: string
  is_preset: boolean
  is_custom: boolean
  tags: string[]
  group_id?: string
  sort_index: number
  notes?: string
  created_at: string
  updated_at: string
}

export interface ToolGroup {
  id: string
  name: string
  created_at: string
  updated_at: string
}

export interface CreateToolPayload {
  name: string
  description?: string
  category?: string
  icon_type?: string
  icon_value?: string
  homepage?: string
  install_methods?: InstallMethod[]
  detect_paths?: string[]
  executable?: string
  executable_path?: string
  launch_args?: string[]
  working_dir?: string
  tags?: string[]
  notes?: string
  group_id?: string
  [key: string]: unknown
}

export interface UpdateToolPayload {
  name?: string
  description?: string
  category?: string
  icon_type?: string
  icon_value?: string
  homepage?: string
  install_methods?: InstallMethod[]
  detect_paths?: string[]
  executable?: string
  executable_path?: string
  launch_args?: string[]
  working_dir?: string
  tags?: string[]
  notes?: string
  group_id?: string
  status?: string
  installed_version?: string
  install_path?: string
  [key: string]: unknown
}
