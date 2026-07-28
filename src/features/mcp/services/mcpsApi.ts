import { invoke } from '@tauri-apps/api/core'
import type { McpServer, CreateMcpPayload, UpdateMcpPayload, McpScanResult } from '../types'
import type { JsonImportPreviewResult } from '@/features/discovery/types'

export interface McpTestResult {
  ok: boolean
  message: string
  transport: string
  protocolVersion?: string
  serverName?: string
  serverVersion?: string
  capabilities: string[]
  latencyMs: number
}

export type McpClientTarget = 'codex' | 'claudeDesktop'

export interface McpClientDeploymentPreview {
  client: McpClientTarget
  path: string
  serverName: string
  exists: boolean
  action: 'add' | 'replace' | 'unchanged'
  before?: unknown
  after: unknown
  stateHash: string
  warnings: string[]
}

export interface McpClientDeploymentResult {
  path: string
  backupPath?: string
  changed: boolean
  message: string
}

export async function getMcpList(): Promise<McpServer[]> {
  return invoke<McpServer[]>('get_mcp_list')
}

export async function getMcpDetail(id: string): Promise<McpServer> {
  return invoke<McpServer>('get_mcp_detail', { id })
}

export async function addMcp(payload: CreateMcpPayload): Promise<McpServer> {
  return invoke<McpServer>('add_mcp', { payload })
}

export async function updateMcp(id: string, payload: UpdateMcpPayload): Promise<McpServer> {
  return invoke<McpServer>('update_mcp', { id, payload })
}

export async function deleteMcp(id: string): Promise<boolean> {
  return invoke<boolean>('delete_mcp', { id })
}

export async function testMcpConnection(id: string): Promise<McpTestResult> {
  return invoke<McpTestResult>('test_mcp_connection', { id })
}

export async function previewMcpClientDeployment(
  id: string,
  client: McpClientTarget,
): Promise<McpClientDeploymentPreview> {
  return invoke<McpClientDeploymentPreview>('preview_mcp_client_deployment', { id, client })
}

export async function deployMcpToClient(
  id: string,
  client: McpClientTarget,
  expectedStateHash: string,
): Promise<McpClientDeploymentResult> {
  return invoke<McpClientDeploymentResult>('deploy_mcp_to_client', {
    id,
    client,
    expectedStateHash,
  })
}

export async function previewMcpImport(json: string): Promise<JsonImportPreviewResult> {
  return invoke<JsonImportPreviewResult>('preview_mcp_import', { json })
}

export async function importMcps(json: string, selectedIndices?: number[]): Promise<McpServer[]> {
  return invoke<McpServer[]>('import_mcps', { json, selectedIndices })
}

export async function exportMcps(ids: string[], includeSecrets = false): Promise<string> {
  return invoke<string>('export_mcps', { ids, includeSecrets })
}

export async function scanMcpInventory(scanId: string): Promise<McpScanResult> {
  return invoke<McpScanResult>('scan_mcp_inventory', { scanId })
}

export async function adoptScannedMcps(keys: string[]): Promise<McpServer[]> {
  return invoke<McpServer[]>('adopt_scanned_mcps', { keys })
}

export async function getMcpScanRoots(): Promise<string[]> {
  return invoke<string[]>('get_mcp_scan_roots')
}

export async function saveMcpScanRoots(roots: string[]): Promise<string[]> {
  return invoke<string[]>('save_mcp_scan_roots', { roots })
}
