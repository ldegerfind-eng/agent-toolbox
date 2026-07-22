import { useState, useCallback } from 'react'
import { useTranslation } from 'react-i18next'
import { useToolsStore } from '../stores/toolsStore'
import * as api from '../services/toolsApi'
import type { CreateToolPayload, UpdateToolPayload } from '../types'
import { toast } from 'sonner'
import { listen } from '@tauri-apps/api/event'

export function useTools() {
  const { tools, loading, error, loadTools } = useToolsStore()
  return { tools, loading, error, loadTools }
}

export function useToolActions() {
  const { t } = useTranslation()
  const { addTool, removeTool, updateToolInList, loadTools } = useToolsStore()
  const [acting, setActing] = useState(false)

  const add = useCallback(async (payload: CreateToolPayload) => {
    setActing(true)
    try {
      const tool = await api.addCustomTool(payload)
      addTool(tool)
      toast.success(t('tools.toast_added'))
      return tool
    } catch (e) {
      toast.error(t('tools.toast_add_failed', { error: String(e) }))
      throw e
    } finally {
      setActing(false)
    }
  }, [addTool, t])

  const update = useCallback(async (id: string, payload: UpdateToolPayload) => {
    setActing(true)
    try {
      const tool = await api.updateTool(id, payload)
      updateToolInList(tool)
      return tool
    } catch (e) {
      toast.error(t('tools.toast_update_failed', { error: String(e) }))
      throw e
    } finally {
      setActing(false)
    }
  }, [t, updateToolInList])

  const remove = useCallback(async (id: string) => {
    setActing(true)
    try {
      await api.deleteTool(id)
      removeTool(id)
      toast.success(t('tools.toast_removed'))
    } catch (e) {
      toast.error(t('tools.toast_delete_failed', { error: String(e) }))
      throw e
    } finally {
      setActing(false)
    }
  }, [removeTool, t])

  const install = useCallback(async (id: string, methodId?: string) => {
    setActing(true)
    const toastId = toast.loading(t('tools.toast_installing'))
    const unlisten = await listen<{ tool_id: string; percent: number; message: string; error?: string }>(
      'tool-install-progress',
      ({ payload }) => {
        if (payload.tool_id === id) {
          toast.loading(`${payload.percent}%: ${payload.message}`, { id: toastId })
        }
      },
    )
    try {
      await api.installTool(id, methodId)
      await loadTools()
      toast.success('Installation complete', { id: toastId })
    } catch (e) {
      toast.error(t('tools.toast_install_failed', { error: String(e) }), { id: toastId })
      throw e
    } finally {
      unlisten()
      setActing(false)
    }
  }, [loadTools, t])

  const launch = useCallback(async (id: string) => {
    try {
      await api.launchTool(id)
      toast.success(t('tools.toast_launched'))
    } catch (e) {
      toast.error(t('tools.toast_launch_failed', { error: String(e) }))
    }
  }, [t])

  const uninstall = useCallback(async (id: string) => {
    setActing(true)
    try {
      await api.uninstallTool(id)
      await loadTools()
      toast.success(t('tools.toast_uninstalled'))
    } catch (e) {
      toast.error(t('tools.toast_uninstall_failed', { error: String(e) }))
    } finally {
      setActing(false)
    }
  }, [loadTools, t])

  const detect = useCallback(async () => {
    setActing(true)
    try {
      await api.detectTools()
      await loadTools()
      toast.success(t('tools.toast_detect_complete'))
    } catch (e) {
      toast.error(t('tools.toast_detect_failed', { error: String(e) }))
    } finally {
      setActing(false)
    }
  }, [loadTools, t])

  return { add, update, remove, install, uninstall, launch, detect, acting }
}
