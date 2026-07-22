import { invoke } from '@tauri-apps/api/core'

export async function cancelScan(scanId: string): Promise<boolean> {
  return invoke<boolean>('cancel_scan', { scanId })
}
