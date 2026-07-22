import { createBrowserRouter, Navigate } from 'react-router-dom'
import MainLayout from '@/components/layout/MainLayout'
import { PAGE_ROUTES } from './routeConfig'

export const router = createBrowserRouter([
  {
    element: <MainLayout />,
    children: [
      { index: true, element: <Navigate to="/tools" replace /> },
      ...PAGE_ROUTES.map(({ path, component: Component }) => ({
        path,
        element: <Component />,
      })),
    ],
  },
])
