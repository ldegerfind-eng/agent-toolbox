import { clsx, type ClassValue } from 'clsx'
import { twMerge } from 'tailwind-merge'
import { Code2, Terminal, Bot, Package, Wrench } from 'lucide-react'

export function cn(...inputs: ClassValue[]) {
  return twMerge(clsx(inputs))
}

export const CATEGORY_ICONS: Record<string, typeof Wrench> = {
  editor: Code2,
  terminal: Terminal,
  assistant: Bot,
  manager: Package,
  other: Wrench,
}

export function getCategoryIcon(category: string) {
  return CATEGORY_ICONS[category] || Wrench
}

export function getFaviconUrl(homepage?: string): string | null {
  if (!homepage) return null
  try {
    const domain = new URL(homepage).hostname
    return `https://www.google.com/s2/favicons?domain=${domain}&sz=64`
  } catch {
    return null
  }
}

export function getToolIconUrl(iconValue?: string, homepage?: string): string | null {
  if (!iconValue) return getFaviconUrl(homepage)
  if (iconValue.startsWith('http') || iconValue.startsWith('data:') || iconValue.startsWith('asset://')) {
    return iconValue
  }
  return null
}
