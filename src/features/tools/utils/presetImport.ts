import type { DiscoveredTool } from '../services/toolsApi'
import type { CreateToolPayload, InstallMethod, Tool } from '../types'

export function buildPresetImportPayload(
  preset: Tool,
  discovered?: DiscoveredTool,
): CreateToolPayload {
  const discoveredPath = discovered?.exe_path || discovered?.install_path
  const detectPaths = [...new Set([
    ...(preset.detect_paths ?? []),
    ...(discoveredPath ? [discoveredPath] : []),
  ])]

  return {
    name: preset.name,
    description: preset.description,
    category: preset.category,
    icon_type: preset.icon_type,
    icon_value: preset.icon_value,
    homepage: preset.homepage,
    install_methods: preset.install_methods as InstallMethod[],
    detect_paths: detectPaths,
    executable: discovered?.executable || preset.executable || undefined,
    executable_path: discovered?.exe_path || preset.executable_path,
    launch_args: preset.launch_args,
    working_dir: preset.working_dir,
    tags: preset.tags,
    notes: preset.notes,
  }
}
