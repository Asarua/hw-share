import { Check, Laptop, Monitor, Smartphone, Tablet } from 'lucide-react'
import type { Peer } from '../../generated/contracts'
import type { Sharing } from './useSharing'

function Device({ peer }: { peer: Peer }) {
  const Icon = { phone: Smartphone, computer: Monitor, tablet: Tablet, unknown: Laptop }[peer.kind] ?? Laptop
  return <>
    <span className={`device-icon ${peer.kind}`}><Icon size={24} /></span>
    <span className="lines">
      <strong title={peer.name} dir="auto">{peer.name || '未命名设备'}</strong>
      <small>{peer.host}:{peer.port}</small>
    </span>
  </>
}

type DeviceChoicesProps = Pick<Sharing, 'selected' | 'select'> & {
  peers: Peer[]
  locked: boolean
}

export function DeviceChoices({ peers, selected, select, locked }: DeviceChoicesProps) {
  return (
    <div className="scroll-list devices" role="group" aria-label="选择接收设备">
      {peers.map(peer => {
        const chosen = peer.id === selected?.id
        return (
          <button key={peer.id} className="device" disabled={locked} aria-pressed={chosen}
            onClick={() => select(chosen ? null : peer)}>
            <Device peer={peer} />
            <span className="choice">{chosen && <Check size={13} strokeWidth={3} />}</span>
          </button>
        )
      })}
    </div>
  )
}
