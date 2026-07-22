import type { DiscoveryPreviewItem } from './components/DiscoveryPreviewDialog'

export interface JsonImportPreviewResult {
  items: DiscoveryPreviewItem[]
  warnings: string[]
}
