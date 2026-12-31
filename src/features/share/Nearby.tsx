import { LoaderCircle, Radar, Radio, RefreshCw } from 'lucide-react'
import type { Snapshot } from '../../generated/contracts'
import { NearbyArt } from './artwork/Illustrations'
import { DesktopNearby } from './DesktopNearby'
import { DeviceChoices } from './DeviceChoices'
import { SafetyNote } from './SafetyNote'
import type { Sharing } from './useSharing'

type NearbyProps = {
  state: Snapshot
  sharing: Sharing
  edit: () => void
  openFolder: () => void
}

export function Nearby({ state, sharing, edit, openFolder }: NearbyProps) {
  const { mobile, peers, running, busy } = state
  const { scanning, scan, canScan, selected, select, toggleService } = sharing
  const { locked } = state.actions
  const devices = <DeviceChoices peers={peers} selected={selected} select={select} locked={locked} />
  const refresh = (
    <button className={mobile ? 'link' : 'icon-btn'} aria-label="重新搜索设备"
      title={mobile ? undefined : '重新搜索设备'} disabled={!canScan} onClick={scan}>
      <RefreshCw className={scanning ? 'spin' : ''} />
      {mobile && (scanning ? '搜索中' : '刷新')}
    </button>
  )
  const hint = mobile
    ? running ? '请确认对方已开启共享，并连接了同一个局域网。' : '开启后，同一网络中的设备可以发现你。'
    : running ? '请确认对方已开启共享，并接入同一局域网。' : '开启后，同一局域网内的设备就能发现你。'
  const StartIcon = mobile ? Radar : Radio
  const empty = (
    <div className="discovery-copy">
      <h3>{running ? scanning ? '正在搜索附近设备' : '暂未发现设备' : '局域网共享已关闭'}</h3>
      <p>{hint}</p>
      {!running && <button className="btn primary start" disabled={locked} onClick={toggleService}>
        {busy ? <LoaderCircle className="spin" /> : <StartIcon />}开启共享
      </button>}
    </div>
  )

  if (!mobile) {
    return <DesktopNearby state={state} devices={devices} empty={empty} refresh={refresh}
      edit={edit} openFolder={openFolder} />
  }
  return (
    <section className={selected ? 'panel nearby has-choice' : 'panel nearby'}>
      <div className="panel-head">
        <h2><Radar />附近设备{running && <span className="count">{peers.length}</span>}</h2>
        {running && <div className="actions">
          {selected && <button className="link compact-only" onClick={() => select(null)} disabled={locked}>重选</button>}
          {refresh}
        </div>}
      </div>
      {running && peers.length > 0
        ? devices
        : <div className="discovery"><NearbyArt active={running} />{empty}</div>}
      <SafetyNote />
    </section>
  )
}
