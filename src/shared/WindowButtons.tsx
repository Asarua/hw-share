import { useEffect, useState } from 'react'
import { Minus, Square, X } from 'lucide-react'
import type { WindowControls } from '../platform/port'

// The macOS overlay keeps its native traffic lights. On Windows and Linux
// close() still goes through the native close request and tray preference.
export function WindowButtons({ controls }: { controls: WindowControls }) {
  const [maximized, setMaximized] = useState(false)
  const [failed, setFailed] = useState(false)
  useEffect(() => {
    let timer: number
    let disposed = false
    const update = () => {
      window.clearTimeout(timer)
      timer = window.setTimeout(() => {
        controls.isMaximized().then(value => {
          if (!disposed) setMaximized(value)
        }).catch(() => setFailed(true))
      }, 60)
    }
    update()
    window.addEventListener('resize', update)
    return () => {
      disposed = true
      window.removeEventListener('resize', update)
      window.clearTimeout(timer)
    }
  }, [controls])
  useEffect(() => {
    if (!failed) return
    const timer = window.setTimeout(() => setFailed(false), 3500)
    return () => window.clearTimeout(timer)
  }, [failed])
  async function run(action: 'minimize' | 'toggleMaximize' | 'close') {
    try {
      setFailed(false)
      await controls[action]()
    } catch {
      setFailed(true)
    }
  }
  const label = maximized ? '还原' : '最大化'
  return <div className="caption" data-tauri-drag-region="false">
    <button title="最小化" aria-label="最小化" onClick={() => run('minimize')}><Minus /></button>
    <button title={label} aria-label={label} onClick={() => run('toggleMaximize')}>
      {maximized ? <svg viewBox="0 0 16 16" aria-hidden="true">
        <path d="M5 5V2.5H13.5V11H11M2.5 5.5H10.5V13.5H2.5Z" />
      </svg> : <Square size={13} />}
    </button>
    <button className="close-window" title="关闭窗口" aria-label="关闭窗口" onClick={() => run('close')}><X /></button>
    {failed && <span role="alert" className="caption-error">窗口操作失败</span>}
  </div>
}
