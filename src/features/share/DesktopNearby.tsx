import { useState, type ReactNode } from 'react'
import { FolderOpen, List, Monitor, PencilLine, Radar } from 'lucide-react'
import type { Snapshot } from '../../generated/contracts'
import { LaptopArt } from './artwork/LaptopArt'

function Rings({ active }: { active: boolean }) {
  return <div aria-hidden="true" className={active ? 'orbits pulsing' : 'orbits'}>
    <i /><i /><i /><i />
  </div>
}

type DesktopNearbyProps = {
  state: Snapshot
  devices: ReactNode
  empty: ReactNode
  refresh: ReactNode
  edit: () => void
  openFolder: () => void
}

export function DesktopNearby({ state, devices, empty, refresh, edit, openFolder }: DesktopNearbyProps) {
  const [list, setList] = useState(false)
  const count = state.peers.length
  const showPeers = state.running && count > 0
  const asList = showPeers && (list || count > 4)
  const view = list ? '切换到雷达视图' : '切换到列表视图'
  return <section className="nearby" aria-labelledby="nearby-title">
    <div className="panel-head">
      <h2 id="nearby-title">附近设备{state.running && <span className="count">{count}</span>}</h2>
      {state.running && <div className="actions">
        {showPeers && count <= 4 && <button className="icon-btn" aria-label={view} title={view}
          onClick={() => setList(!list)}>{list ? <Radar /> : <List />}</button>}
        {refresh}
      </div>}
    </div>
    {asList ? <div className="peer-list">{devices}</div>
      : <div className={showPeers ? 'radar peers-visible' : 'radar'} data-count={count}>
        <Rings active={state.running && !state.sending} />
        <div className="local-station">
          <LaptopArt />
          {showPeers && <span>本机</span>}
        </div>
        {showPeers ? devices : empty}
      </div>}
    <div className="desk-foot">
      <button onClick={edit} className="machine" title={'本机 · ' + state.name}>
        <Monitor /><strong dir="auto">{state.name || '未命名设备'}</strong><PencilLine />
      </button>
      {state.capabilities.folders && <button className="folder-shortcut" onClick={openFolder} disabled={!state.available || !state.saveDir}
        title="打开接收文件夹"><FolderOpen />接收文件夹</button>}
    </div>
  </section>
}
