import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import SkillsPage from './SkillsPage'
import type { Skill } from '../types'

const {
  addSkillMock,
  checkSkillHealthMock,
  finishMock,
  getSkillScanRootsMock,
  loadSkillsMock,
  openDialogMock,
  removeSkillMock,
  scanSkillInventoryMock,
  updateSkillInListMock,
} = vi.hoisted(() => ({
  addSkillMock: vi.fn(),
  checkSkillHealthMock: vi.fn(),
  finishMock: vi.fn(),
  getSkillScanRootsMock: vi.fn(),
  loadSkillsMock: vi.fn(),
  openDialogMock: vi.fn(),
  removeSkillMock: vi.fn(),
  scanSkillInventoryMock: vi.fn(),
  updateSkillInListMock: vi.fn(),
}))

const skill: Skill = {
  id: 'skill-1',
  name: 'review-pack',
  description: 'Review code changes',
  source_type: 'local',
  central_path: 'D:\\skills\\review-pack',
  source_health: 'unknown',
  status: 'ok',
  target_path: 'D:\\skills\\review-pack',
  tags: ['review'],
  sort_index: 0,
  independent_copy: false,
  created_at: '2026-07-27T00:00:00Z',
  updated_at: '2026-07-27T00:00:00Z',
}

vi.mock('../stores/skillsStore', () => ({
  useSkillsStore: () => ({
    skills: [skill],
    loading: false,
    error: null,
    loadSkills: loadSkillsMock,
    addSkill: addSkillMock,
    removeSkill: removeSkillMock,
    updateSkillInList: updateSkillInListMock,
  }),
}))

vi.mock('../services/skillsApi', () => ({
  checkSkillHealth: checkSkillHealthMock,
  getSkillScanRoots: getSkillScanRootsMock,
  scanSkillInventory: scanSkillInventoryMock,
  addSkill: vi.fn(),
  updateSkill: vi.fn(),
  deleteSkill: vi.fn(),
  syncSkill: vi.fn(),
  adoptScannedSkills: vi.fn(),
  saveSkillScanRoots: vi.fn(),
  exportSkills: vi.fn(),
  previewSkillImport: vi.fn(),
  importSkills: vi.fn(),
}))

vi.mock('../components/AddSkillDialog', () => ({ default: () => null }))
vi.mock('../components/SkillPackageDialog', () => ({ default: () => null }))
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: openDialogMock }))
vi.mock('@/features/discovery/components/JsonImportPreviewDialog', () => ({ default: () => null }))
vi.mock('@/features/discovery/components/ScanProgressDialog', () => ({ default: () => null }))
vi.mock('@/features/discovery/hooks/useScanProgress', () => ({
  useScanProgress: () => ({ begin: () => 'scan-1', finish: finishMock, cancelling: false, progress: null, cancel: vi.fn() }),
}))
vi.mock('@/features/discovery/components/DiscoveryPreviewDialog', () => ({
  default: ({ open, warnings, onOpenChange }: { open: boolean; warnings: string[]; onOpenChange: (open: boolean) => void }) => open ? (
    <div>
      <p>{warnings.join('\n')}</p>
      <button type="button" onClick={() => onOpenChange(false)}>关闭预览</button>
    </div>
  ) : null,
}))

describe('SkillsPage', () => {
  beforeEach(() => {
    vi.clearAllMocks()
    getSkillScanRootsMock.mockResolvedValue([])
    openDialogMock.mockResolvedValue(null)
  })

  it('uses the selected project scope and clearly reports an incomplete scan', async () => {
    const user = userEvent.setup()
    scanSkillInventoryMock.mockResolvedValue({
      candidates: [],
      warnings: ['已达到候选上限'],
      roots: ['D:\\work'],
      scanned_directories: 500,
      complete: false,
    })
    render(<SkillsPage />)

    await user.click(screen.getByRole('button', { name: '扫描项目' }))
    await user.click(screen.getByRole('button', { name: '扫描全部固定磁盘' }))

    await waitFor(() => expect(scanSkillInventoryMock).toHaveBeenCalledWith('scan-1', { mode: 'allProjects', roots: [] }))
    expect(screen.getByText(/扫描结果不完整。已检查 500 个目录/)).toBeInTheDocument()
    expect(screen.getByText(/已达到候选上限/)).toBeInTheDocument()

    await user.click(screen.getByRole('button', { name: '关闭预览' }))
    expect(addSkillMock).not.toHaveBeenCalled()
  })

  it('refreshes health without triggering a synchronization', async () => {
    const user = userEvent.setup()
    checkSkillHealthMock.mockResolvedValue([{ ...skill, source_health: 'missing', health_message: 'SKILL.md is missing' }])
    render(<SkillsPage />)

    await user.click(screen.getByRole('button', { name: '检查健康' }))

    await waitFor(() => expect(checkSkillHealthMock).toHaveBeenCalledWith([]))
    expect(updateSkillInListMock).toHaveBeenCalledWith(expect.objectContaining({
      id: 'skill-1',
      source_health: 'missing',
    }))
  })

  it('limits project scans to user-selected directories', async () => {
    const user = userEvent.setup()
    const root = 'D:\\work\\agent-toolbox'
    openDialogMock.mockResolvedValue(root)
    scanSkillInventoryMock.mockResolvedValue({
      candidates: [],
      warnings: [],
      roots: [root],
      scanned_directories: 1,
      complete: true,
    })
    render(<SkillsPage />)

    await user.click(screen.getByRole('button', { name: '扫描项目' }))
    await user.click(screen.getByRole('button', { name: '选择项目目录' }))
    await waitFor(() => expect(screen.getByDisplayValue(root)).toBeInTheDocument())
    await user.click(screen.getByRole('button', { name: '扫描 1 个目录' }))

    await waitFor(() => expect(scanSkillInventoryMock).toHaveBeenCalledWith('scan-1', {
      mode: 'selectedRoots',
      roots: [root],
    }))
  })
})
