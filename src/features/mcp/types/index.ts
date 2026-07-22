export interface McpServer {
  id: string
  name: string
  server_type: 'stdio' | 'http' | 'sse'
  server_config: {
    command?: string
    args?: string[]
    env?: Record<string, string>
    url?: string
    headers?: Record<string, string>
  }
  description?: string
  timeout?: number
  tags: string[]
  sort_index: number
  notes?: string
  trusted: boolean
  created_at: string
  updated_at: string
}

export interface CreateMcpPayload {
  name: string
  server_type?: string
  server_config?: Record<string, unknown>
  description?: string
  timeout?: number
  tags?: string[]
  notes?: string
  trusted?: boolean
}

export interface UpdateMcpPayload {
  name?: string
  server_type?: string
  server_config?: Record<string, unknown>
  description?: string
  timeout?: number
  tags?: string[]
  notes?: string
  trusted?: boolean
}

export interface McpScanCandidate {
  key: string
  name: string
  server_type: 'stdio' | 'http' | 'sse'
  source_path: string
  preview: string
  status: 'new' | 'managed' | 'duplicate' | 'invalid'
  message?: string
}

export interface McpScanResult {
  candidates: McpScanCandidate[]
  warnings: string[]
}
