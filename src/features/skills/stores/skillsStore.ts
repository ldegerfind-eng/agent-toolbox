import { create } from 'zustand'
import type { Skill } from '../types'
import * as api from '../services/skillsApi'
import { deduplicateSkills } from '../utils/skillSource'

interface SkillsState {
  skills: Skill[]
  loading: boolean
  error: string | null
  loadSkills: () => Promise<void>
  addSkill: (skill: Skill) => void
  removeSkill: (id: string) => void
  removeSkills: (ids: string[]) => void
  updateSkillInList: (skill: Skill) => void
}

export const useSkillsStore = create<SkillsState>((set) => ({
  skills: [],
  loading: false,
  error: null,

  loadSkills: async () => {
    set({ loading: true, error: null })
    try {
      const skills = await api.getSkillList()
      set({ skills: deduplicateSkills(skills), loading: false })
    } catch (e) {
      set({ error: String(e), loading: false })
    }
  },

  addSkill: (skill: Skill) => set((state) => ({
    skills: deduplicateSkills([skill, ...state.skills.filter((item) => item.id !== skill.id)]),
  })),

  removeSkill: (id: string) => set((state) => ({
    skills: state.skills.filter((skill) => skill.id !== id),
  })),

  removeSkills: (ids: string[]) => {
    const idSet = new Set(ids)
    set((state) => ({ skills: state.skills.filter((skill) => !idSet.has(skill.id)) }))
  },

  updateSkillInList: (skill: Skill) => set((state) => ({
    skills: deduplicateSkills([skill, ...state.skills.filter((item) => item.id !== skill.id)]),
  })),
}))
