import { lazy } from 'react'

interface RouteEntry {
  path: string
  component: React.LazyExoticComponent<React.ComponentType>
}

export const PAGE_ROUTES: RouteEntry[] = [
  { path: '/dashboard', component: lazy(() => import('@/features/dashboard/pages/DashboardPage')) },
  { path: '/tools', component: lazy(() => import('@/features/tools/pages/ToolsPage')) },
  { path: '/tools/:id', component: lazy(() => import('@/features/tools/pages/ToolDetailPage')) },
  { path: '/skills', component: lazy(() => import('@/features/skills/pages/SkillsPage')) },
  { path: '/mcp', component: lazy(() => import('@/features/mcp/pages/McpPage')) },
  { path: '/artifacts', component: lazy(() => import('@/features/artifacts/pages/ArtifactsPage')) },
  { path: '/settings', component: lazy(() => import('@/features/settings/pages/SettingsPage')) },
]
