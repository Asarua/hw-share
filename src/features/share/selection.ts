import type { Peer, Snapshot } from '../../generated/contracts'

function retainedPeer(previous: Peer | null, peers: Peer[]): Peer | null {
  if (!previous) return null
  const matches = peers.filter(peer => peer.id === previous.id)
  if (matches.length !== 1) return null
  const [current] = matches
  return current.name === previous.name && current.host === previous.host &&
    current.port === previous.port && current.kind === previous.kind ? current : null
}

// A valid choice can stay visible even while the host has disabled sending.
export function selectionFor(state: Pick<Snapshot, 'actions' | 'peers'>, choice: Peer | null) {
  const selected = retainedPeer(choice, state.peers)
  return { selected, recipient: state.actions.canSend ? selected : null }
}
