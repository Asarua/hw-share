import { useEffect, useState, type ReactNode } from 'react'
import { getCurrentWindow } from '@tauri-apps/api/window'
import {
  FolderOpen, List, LoaderCircle, Minus, Monitor, PencilLine, Radar, Radio,
  RefreshCw, ShieldCheck, Square, X,
} from 'lucide-react'
import type { useShare } from './api'
import { LaptopArt } from './LaptopArt'

type Share = ReturnType<typeof useShare>

// The macOS overlay keeps its native traffic lights. On Windows and Linux
// close() still goes through the native close request and tray preference.
export function WindowButtons() {
  const [maximized, setMaximized] = useState(false)
  const [failed, setFailed] = useState(false)
  useEffect(() => {
    let timer: number
    let disposed = false
    const update = () => {
      window.clearTimeout(timer)
      timer = window.setTimeout(() => {
        getCurrentWindow().isMaximized().then(value => {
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
  }, [])
  useEffect(() => {
    if (!failed) return
    const timer = window.setTimeout(() => setFailed(false), 3500)
    return () => window.clearTimeout(timer)
  }, [failed])
  async function run(action: 'minimize' | 'toggleMaximize' | 'close') {
    try {
      setFailed(false)
      await getCurrentWindow()[action]()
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

function Rings({ active }: { active: boolean }) {
  return <div aria-hidden="true" className={active ? 'orbits pulsing' : 'orbits'}>
    <i /><i /><i /><i />
  </div>
}

export function DesktopNearby({ app, devices, edit }: {
  app: Share; devices: ReactNode; edit: () => void
}) {
  const [list, setList] = useState(false)
  const count = app.peers.length
  const locked = !app.available || app.busy || app.sending
  const showPeers = app.running && count > 0
  const asList = showPeers && (list || count > 4)
  const view = list ? '切换到雷达视图' : '切换到列表视图'
  return <section className="nearby" aria-labelledby="nearby-title">
    <div className="panel-head">
      <h2 id="nearby-title">附近设备{app.running && <span className="count">{count}</span>}</h2>
      {app.running && <div className="actions">
        {showPeers && count <= 4 && <button className="icon-btn" aria-label={view} title={view}
          onClick={() => setList(!list)}>{list ? <Radar /> : <List />}</button>}
        <button className="icon-btn" aria-label="重新搜索设备" title="重新搜索设备"
          disabled={locked || app.scanning} onClick={app.scan}>
          <RefreshCw className={app.scanning ? 'spin' : ''} />
        </button>
      </div>}
    </div>
    {asList ? <div className="peer-list">{devices}</div>
      : <div className={showPeers ? 'radar peers-visible' : 'radar'} data-count={count}>
        <Rings active={app.running && !app.sending} />
        <div className="local-station">
          <LaptopArt />
          {showPeers && <span>本机</span>}
        </div>
        {showPeers ? devices : <div className="discovery-copy">
          <h3>{app.running ? app.scanning ? '正在搜索附近设备' : '暂未发现设备' : '局域网共享已关闭'}</h3>
          <p>{app.running ? '请确认对方已开启共享，并接入同一局域网。' : '开启后，同一局域网内的设备就能发现你。'}</p>
          {!app.running && <button className="btn primary start" disabled={locked} onClick={app.toggleService}>
            {app.busy ? <LoaderCircle className="spin" /> : <Radio />}开启共享
          </button>}
        </div>}
      </div>}
    <div className="desk-foot">
      <button onClick={edit} className="machine" title={'本机 · ' + app.name}>
        <Monitor /><strong dir="auto">{app.name || '未命名设备'}</strong><PencilLine />
      </button>
      <button className="folder-shortcut" onClick={app.openFolder} disabled={!app.available || !app.saveDir}
        title="打开接收文件夹"><FolderOpen />接收文件夹</button>
    </div>
  </section>
}

export function SafetyNote() {
  return <div className="assurance"><ShieldCheck />每次收件都需要你确认</div>
}
