import { describe, expect, it } from 'vitest'
import type { ProjectSkill, ProjectWorkspace } from '../types/workspace'
import { buildProjectExplorerTree } from './workspaceExplorerTree'

describe('workspaceExplorerTree', () => {
  it('uses real relative path segments and omits adapter classifications', () => {
    const skill = {
      skillId: 'd:/ResumeSkills/skills/academic-cv-builder',
      projectId: 'd:/ResumeSkills',
      projectRoot: 'D:\\ResumeSkills',
      relativeToProject: 'skills/academic-cv-builder',
      relativeToSkillsRoot: 'academic-cv-builder',
      rootId: 'd:/ResumeSkills/skills',
      skillsRoot: 'D:\\ResumeSkills\\skills',
      skillFolderName: 'academic-cv-builder',
      toolName: '未分类',
    } as ProjectSkill
    const project = {
      projectId: skill.projectId,
      projectName: 'ResumeSkills',
      projectRoot: skill.projectRoot,
      toolGroups: [{
        groupId: 'unclassified',
        toolName: '未分类',
        roots: [{ rootId: skill.rootId, relativeSkillsRoot: 'skills', skillsRoot: skill.skillsRoot }],
        skills: [skill],
      }],
    } as ProjectWorkspace

    const tree = buildProjectExplorerTree(project)

    expect(tree.directories).toHaveLength(1)
    expect(tree.directories[0].name).toBe('skills')
    expect(tree.directories[0].skills).toEqual([skill])
    expect(tree.directories[0].skillCount).toBe(1)
    expect(tree.directories.map((node) => node.name)).not.toContain('未分类')
  })

  it('does not place an adapter name into the directory hierarchy', () => {
    const project = {
      projectId: 'global',
      projectName: '全局 Skills',
      projectRoot: '',
      toolGroups: [{
        groupId: 'global:cursor',
        toolName: 'Cursor',
        roots: [{ rootId: 'd:/global/skills', relativeSkillsRoot: 'D:/global/skills', skillsRoot: 'D:/global/skills' }],
        skills: [{ skillId: 'skill', projectId: 'global', projectRoot: 'D:/global/skills', rootId: 'd:/global/skills', skillsRoot: 'D:/global/skills', relativeToProject: 'review', relativeToSkillsRoot: 'review', skillFolderName: 'review' }],
      }],
    } as ProjectWorkspace

    const tree = buildProjectExplorerTree(project)

    expect(tree.directories.map((node) => node.name)).not.toContain('Cursor')
  })

  it('keeps a first-level Skill as a folder and only treats the project root itself as a direct SKILL.md', () => {
    const firstLevel = {
      skillId: 'd:/project/good-talk', projectId: 'd:/project', projectRoot: 'D:/project',
      relativeToProject: 'good-talk', relativeToSkillsRoot: 'good-talk', rootId: 'd:/project',
      skillsRoot: 'D:/project', skillFolderName: 'good-talk', toolName: '未分类',
    } as ProjectSkill
    const projectRootSkill = {
      ...firstLevel,
      skillId: 'd:/project',
      relativeToProject: '',
      relativeToSkillsRoot: '',
      skillFolderName: 'project',
    }
    const project = {
      projectId: 'd:/project', projectName: 'project', projectRoot: 'D:/project',
      toolGroups: [{ groupId: 'unclassified', toolName: '未分类', roots: [], skills: [firstLevel, projectRootSkill] }],
    } as ProjectWorkspace

    const tree = buildProjectExplorerTree(project)

    expect(tree.directories).toEqual([])
    expect(tree.rootSkills).toEqual([firstLevel])
    expect(tree.directSkills).toEqual([projectRootSkill])
  })
})
