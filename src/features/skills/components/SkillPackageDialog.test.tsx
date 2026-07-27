import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import SkillPackageDialog from './SkillPackageDialog'

const api = vi.hoisted(() => ({
  listSkillPackageFiles: vi.fn(),
  readSkillPackageFile: vi.fn(),
  writeSkillPackageFile: vi.fn(),
}))

vi.mock('../services/skillsApi', () => ({
  ...api,
}))

describe('SkillPackageDialog', () => {
  it('opens the Skill guide and saves editable package files', async () => {
    const user = userEvent.setup()
    api.listSkillPackageFiles.mockResolvedValue([
      { path: 'SKILL.md', is_dir: false, editable: true },
      { path: 'scripts', is_dir: true, editable: false },
      { path: 'scripts/helper.ts', is_dir: false, editable: true },
      { path: 'logo.png', is_dir: false, editable: false },
    ])
    api.readSkillPackageFile.mockResolvedValue('# Skill')
    api.writeSkillPackageFile.mockResolvedValue({ id: 'skill-1', name: 'review-pack' })
    const onSkillUpdated = vi.fn()

    render(
      <SkillPackageDialog
        skill={{ id: 'skill-1', name: 'review-pack' } as any}
        onClose={vi.fn()}
        onSkillUpdated={onSkillUpdated}
      />,
    )

    expect((await screen.findAllByText('SKILL.md')).length).toBeGreaterThan(0)
    expect(screen.getByText('helper.ts')).toBeInTheDocument()
    expect(screen.getByText('logo.png')).toBeInTheDocument()
    expect(await screen.findByDisplayValue('# Skill')).toBeInTheDocument()

    await user.click(screen.getByText('helper.ts'))
    expect(api.readSkillPackageFile).toHaveBeenLastCalledWith('skill-1', 'scripts/helper.ts')
    await user.clear(screen.getByRole('textbox'))
    await user.type(screen.getByRole('textbox'), 'export const value = 2;')
    await user.click(screen.getByRole('button', { name: '保存文件' }))

    expect(api.writeSkillPackageFile).toHaveBeenCalledWith('skill-1', 'scripts/helper.ts', 'export const value = 2;')
    expect(onSkillUpdated).toHaveBeenCalled()
  })
})
