import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { MemoryRouter } from 'react-router-dom'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import i18n from '@/i18n'
import Sidebar from './Sidebar'

const themeState = vi.hoisted(() => ({
  mode: 'dark' as 'light' | 'dark' | 'system',
  resolvedTheme: 'dark' as 'light' | 'dark',
  isInitialized: true,
  setMode: vi.fn<(mode: 'light' | 'dark' | 'system') => Promise<void>>(),
}))

vi.mock('@/stores/themeStore', () => ({
  useThemeStore: (selector: (state: typeof themeState) => unknown) => selector(themeState),
}))

function renderSidebar() {
  return render(
    <MemoryRouter initialEntries={['/dashboard']}>
      <Sidebar />
    </MemoryRouter>,
  )
}

describe('Sidebar theme shortcut', () => {
  beforeEach(async () => {
    await i18n.changeLanguage('zh-CN')
  })

  it('switches from dark mode to light mode', async () => {
    const setMode = vi.fn().mockResolvedValue(undefined)
    themeState.mode = 'dark'
    themeState.resolvedTheme = 'dark'
    themeState.setMode = setMode

    renderSidebar()
    const toggle = screen.getByRole('button', { name: '切换至浅色主题' })
    expect(toggle).toHaveAttribute('aria-pressed', 'true')

    await userEvent.click(toggle)
    expect(setMode).toHaveBeenCalledWith('light')
  })

  it('switches from light mode to dark mode', async () => {
    const setMode = vi.fn().mockResolvedValue(undefined)
    themeState.mode = 'light'
    themeState.resolvedTheme = 'light'
    themeState.setMode = setMode

    renderSidebar()
    const toggle = screen.getByRole('button', { name: '切换至深色主题' })
    expect(toggle).toHaveAttribute('aria-pressed', 'false')

    await userEvent.click(toggle)
    expect(setMode).toHaveBeenCalledWith('dark')
  })
})
