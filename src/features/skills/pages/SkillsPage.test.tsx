import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import SkillsPage from './SkillsPage'

vi.mock('../components/workspace/SkillWorkspaceBrowser', () => ({
  SkillWorkspaceBrowser: () => <div>本地 AI Skill 项目浏览器</div>,
}))

vi.mock('../components/ManagedSkillsPanel', () => ({
  default: () => <div>持久化 Skill 管理</div>,
}))

describe('SkillsPage', () => {
  it('shows the workspace browser by default', () => {
    render(<SkillsPage />)
    expect(screen.getByText('本地 AI Skill 项目浏览器')).toBeInTheDocument()
    expect(screen.queryByText('持久化 Skill 管理')).not.toBeInTheDocument()
  })

  it('makes the managed Skill panel reachable', async () => {
    const user = userEvent.setup()
    render(<SkillsPage />)

    await user.click(screen.getByRole('tab', { name: '已管理' }))

    expect(screen.getByText('持久化 Skill 管理')).toBeInTheDocument()
  })
})
