import { create } from 'zustand'
import type { Skill } from '../types'
import * as api from '../services/skillsApi'

interface SkillsState {
  skills: Skill[]
  loading: boolean
  error: string | null
  loadSkills: () => Promise<void>
  addSkill: (skill: Skill) => void
  removeSkill: (id: string) => void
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
      set({ skills, loading: false })
    } catch (e) {
      set({ error: String(e), loading: false })
    }
  },

  addSkill: (skill: Skill) => set((s) => ({ skills: [skill, ...s.skills] })),

  removeSkill: (id: string) => set((s) => ({ skills: s.skills.filter((sk) => sk.id !== id) })),

  updateSkillInList: (skill: Skill) =>
    set((s) => ({ skills: s.skills.map((sk) => (sk.id === skill.id ? skill : sk)) })),
}))
