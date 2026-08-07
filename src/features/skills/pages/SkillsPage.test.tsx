import { render, screen } from '@testing-library/react'
import { describe, expect, it, vi } from 'vitest'
import SkillsPage from './SkillsPage'

vi.mock('../components/workspace/SkillWorkspaceBrowser', () => ({
  SkillWorkspaceBrowser: () => <div>本地 AI Skill 项目浏览器</div>,
}))

describe('SkillsPage', () => {
  it('uses the dedicated workspace browser instead of reconstructing a tree from managed Skill records', () => {
    render(<SkillsPage />)
    expect(screen.getByText('本地 AI Skill 项目浏览器')).toBeInTheDocument()
  })
})