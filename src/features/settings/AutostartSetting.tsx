import { useCallback, useEffect, useRef, useState } from 'react'
import { LoaderCircle, Power, RefreshCw } from 'lucide-react'
import type { SharePort } from '../../platform/port'
import { Switch } from '../../shared/Switch'
import { syncAutostart, type LoginState } from './autostart'

export function AutostartSetting({ tray, access }: { tray: boolean; access: NonNullable<SharePort['autostart']> }) {
  const [state, setState] = useState<LoginState>({ enabled: null })
  const [busy, setBusy] = useState(true)
  const pending = useRef(false)
  const sync = useCallback(async (enabled?: boolean) => {
    if (pending.current) return
    pending.current = true
    setBusy(true)
    try {
      setState(await syncAutostart(access, enabled))
    } finally {
      pending.current = false
      setBusy(false)
    }
  }, [access])
  useEffect(() => {
    const refresh = () => { void sync() }
    refresh()
    window.addEventListener('focus', refresh)
    return () => window.removeEventListener('focus', refresh)
  }, [sync])
  const label = '登录时自动启动'
  return <div className="pref tray-row" aria-busy={busy}>
    <div>
      <h2><Power />{label}</h2>
      <p>{tray ? '登录后在系统托盘中启动。' : '登录后打开主窗口。'}局域网共享仍需手动开启。</p>
      {state.error && <p role="alert" className="error-detail">{state.error}</p>}
    </div>
    {state.enabled === null
      ? busy ? <LoaderCircle className="spin" aria-label="正在读取启动项" />
        : <button className="link" onClick={() => void sync()}><RefreshCw />重试</button>
      : <Switch label={label} on={state.enabled} disabled={busy} toggle={() => void sync(!state.enabled)} />}
  </div>
}
