import { render, screen } from '@testing-library/react'
import type { ComponentProps } from 'react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import SkillScanPreviewDialog from './SkillScanPreviewDialog'
import { buildSkillScanTree } from '../utils/skillScanTree'
import type { SkillScanCandidate } from '../types'

const statusLabels = {
  new: '可导入',
  managed: '已管理',
  duplicate: '重复',
}

const candidate: SkillScanCandidate = {
  name: '代码审查',
  description: '审查变更',
  tags: ['review'],
  absolute_path: 'D:\\workspace\\project-a\\.agents\\skills\\code-review',
  source_root: 'D:\\workspace\\project-a',
  source_relative_path: '.agents/skills/code-review',
  status: 'new',
}

function renderDialog(overrides: Partial<ComponentProps<typeof SkillScanPreviewDialog>> = {}) {
  const props: ComponentProps<typeof SkillScanPreviewDialog> = {
    open: true,
    title: 'Skill 检测结果',
    description: '确认目录包后才会纳管。',
    emptyText: '没有发现新的 Skill。',
    candidates: [candidate],
    warnings: [],
    selectedPaths: [],
    statusLabels,
    selectAllLabel: '全选可导入项',
    clearLabel: '清空选择',
    cancelLabel: '取消',
    confirmLabel: '导入选中项',
    warningsLabel: '扫描警告',
    onOpenChange: vi.fn(),
    onSelectedPathsChange: vi.fn(),
    onConfirm: vi.fn(),
    ...overrides,
  }
  render(<SkillScanPreviewDialog {...props} />)
  return props
}

describe('SkillScanPreviewDialog', () => {
  it('groups candidates under their scan root and relative directory path', () => {
    const tree = buildSkillScanTree([
      candidate,
      {
        ...candidate,
        name: '提交检查',
        absolute_path: 'D:\\workspace\\project-b\\.cursor\\skills\\commit-check',
        source_root: 'D:\\workspace\\project-b',
        source_relative_path: '.cursor/skills/commit-check',
      },
    ])

    expect(tree).toHaveLength(2)
    expect(tree[0]).toMatchObject({ name: 'D:\\workspace\\project-a' })
    expect(tree[0].children[0].name).toBe('.agents')
    expect(tree[0].children[0].children[0].name).toBe('skills')
    expect(tree[0].children[0].children[0].children[0]).toMatchObject({
      name: 'code-review',
      candidate: { absolute_path: candidate.absolute_path },
    })
  })

  it('shows SKILL.md inside the package directory and selects only the package', async () => {
    const user = userEvent.setup()
    const onSelectedPathsChange = vi.fn()
    renderDialog({ onSelectedPathsChange })

    await user.click(screen.getByRole('button', { name: '展开 D:\\workspace\\project-a\\.agents' }))
    await user.click(screen.getByRole('button', { name: '展开 D:\\workspace\\project-a\\.agents\\skills' }))
    await user.click(screen.getByRole('button', { name: '展开 D:\\workspace\\project-a\\.agents\\skills\\code-review' }))

    expect(screen.getByText('SKILL.md')).toBeInTheDocument()
    expect(screen.queryByRole('checkbox', { name: '选择 SKILL.md' })).not.toBeInTheDocument()

    await user.click(screen.getByRole('checkbox', { name: '选择 代码审查' }))
    expect(onSelectedPathsChange).toHaveBeenCalledWith([candidate.absolute_path])
  })

  it('keeps managed packages selectable so users can update project metadata', async () => {
    const user = userEvent.setup()
    renderDialog({
      candidates: [{ ...candidate, status: 'managed' }],
    })

    await user.click(screen.getByRole('button', { name: '展开 D:\\workspace\\project-a\\.agents' }))
    await user.click(screen.getByRole('button', { name: '展开 D:\\workspace\\project-a\\.agents\\skills' }))

    expect(screen.getByRole('checkbox', { name: '选择 代码审查' })).toBeEnabled()
    expect(screen.getByText('已管理')).toBeInTheDocument()
  })
})
