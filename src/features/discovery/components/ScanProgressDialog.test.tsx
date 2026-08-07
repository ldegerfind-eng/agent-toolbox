import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import ScanProgressDialog from './ScanProgressDialog'

describe('ScanProgressDialog', () => {
  it('shows live progress and exposes cancellation', async () => {
    const onCancel = vi.fn()
    render(
      <ScanProgressDialog
        progress={{
          scanId: 'scan-1',
          domain: 'tools',
          scanned: 125,
          candidates: 7,
          currentPath: 'D:\\soft\\Devin',
          phase: 'scanning',
        }}
        cancelling={false}
        title="正在扫描软件"
        scanningLabel="已检查目录"
        cancellingLabel="正在取消"
        cancelLabel="取消扫描"
        onCancel={onCancel}
      />,
    )

    expect(screen.getByText('已检查目录')).toBeInTheDocument()
    expect(screen.getByText('检查数: 125')).toBeInTheDocument()
    expect(screen.getByText('候选数: 7')).toBeInTheDocument()
    expect(screen.getByText('阶段: scanning')).toBeInTheDocument()
    expect(screen.getByText('D:\\soft\\Devin')).toBeInTheDocument()
    await userEvent.click(screen.getByRole('button', { name: '取消扫描' }))
    expect(onCancel).toHaveBeenCalledOnce()
  })
})
