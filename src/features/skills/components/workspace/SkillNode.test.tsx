import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import { SkillNode } from './SkillNode'
import type { ProjectSkill } from '../../types/workspace'

const skill: ProjectSkill = {
  skillId: 'skill-1', workspaceType: 'project', projectId: 'project-1', projectName: '项目', projectRoot: 'D:\\project',
  toolKey: 'agent-skills', toolName: 'Agent Skills', compatibleToolKeys: [], rootId: 'root-1', skillsRoot: 'D:\\project\\.agents\\skills',
  skillFolderName: 'review', skillDisplayName: 'Review', skillPath: 'D:\\project\\.agents\\skills\\review', realSkillPath: 'D:\\project\\.agents\\skills\\review',
  skillFilePath: 'D:\\project\\.agents\\skills\\review\\SKILL.md', relativeToProject: '.agents/skills/review', relativeToSkillsRoot: 'review',
  frontmatter: {}, valid: true,
}

describe('SkillNode', () => {
  it('uses sibling buttons and supports keyboard selection and location actions', async () => {
    const user = userEvent.setup()
    const onSelect = vi.fn()
    const onReveal = vi.fn()
    const onToggle = vi.fn()
    const onSelectFile = vi.fn()
    const listing = { entries: [{ path: 'references', isDir: true, previewable: false }, { path: 'references/guide.md', isDir: false, previewable: true }, { path: 'SKILL.md', isDir: false, previewable: true }], complete: true }
    const { container, rerender } = render(<SkillNode skill={skill} selected={false} expanded={false} onToggle={onToggle} onSelect={onSelect} onSelectFile={onSelectFile} onReveal={onReveal} loadingPackage={false} />)
    const select = screen.getByRole('button', { name: '选择 Skill review' })
    const reveal = screen.getByRole('button', { name: '定位 Skill review' })

    expect(container.querySelector('button button')).toBeNull()
    select.focus()
    await user.keyboard('{Enter}')
    expect(onSelect).toHaveBeenCalledWith(skill)
    reveal.focus()
    await user.keyboard(' ')
    expect(onReveal).toHaveBeenCalledWith(skill)
    expect(onSelect).toHaveBeenCalledTimes(1)

    await user.click(screen.getByRole('button', { name: '展开 Skill 目录 review' }))
    expect(onToggle).toHaveBeenCalledWith(skill)
    rerender(<SkillNode skill={skill} selected={false} expanded onToggle={onToggle} onSelect={onSelect} onSelectFile={onSelectFile} onReveal={onReveal} listing={listing} loadingPackage={false} />)
    expect(screen.getByText('references')).toBeInTheDocument()
    expect(screen.getByText('references').closest('details')).not.toHaveAttribute('open')
    expect(screen.getByRole('button', { name: '预览文件 references/guide.md' })).toBeInTheDocument()
    expect(screen.getByRole('button', { name: '预览文件 SKILL.md' })).toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: '预览文件 references/guide.md' }))
    expect(onSelectFile).toHaveBeenCalledWith(skill, 'references/guide.md')
  })
})
