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
      set({ skills: normalizeSkills(skills), loading: false })
    } catch (e) {
      set({ error: String(e), loading: false })
    }
  },

  addSkill: (skill: Skill) => set((s) => ({ skills: normalizeSkills([skill, ...s.skills]) })),

  removeSkill: (id: string) => set((s) => ({ skills: s.skills.filter((sk) => sk.id !== id) })),

  updateSkillInList: (skill: Skill) =>
    set((s) => ({ skills: normalizeSkills(s.skills.map((sk) => (sk.id === skill.id ? skill : sk))) })),
}))

function normalizeSkills(skills: Skill[]) {
  const seen = new Set<string>()
  return skills.filter((skill) => {
    const key = `${skill.name.toLowerCase()}::${skill.central_path.toLowerCase()}`
    if (seen.has(key)) return false
    seen.add(key)
    return true
  })
}
