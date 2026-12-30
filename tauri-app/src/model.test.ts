import { describe, it, expect } from 'vitest'
import { maySend, retainedPeer, snapshotAfter, type Peer, type Snapshot } from './model'

const p: Peer = { id: '1', name: 'Phone', host: '192.0.2.1', port: 5684, kind: 'phone' }
const s = { available: true, running: true, busy: false, sending: false, peers: [p], files: [{ id:'f', name:'file', size:1 }], revision: 5 } as Snapshot

describe('only the explicit recipient can receive the approved batch', () => {
  it('never selects a device automatically', () => {
    expect(maySend(s,null)).toBe(false)
    expect(maySend(s,p)).toBe(true)
    expect(maySend({...s,files:[]},p)).toBe(false)
    expect(maySend({...s,sending:true},p)).toBe(false)
    expect(maySend({...s,running:false},p)).toBe(false)
    expect(maySend({...s,available:false},p)).toBe(false)
  })
  it('rejects stale, duplicate and missing choices', () => {
    expect(retainedPeer(p,[])).toBeNull()
    expect(retainedPeer(p,[p,p])).toBeNull()
    for (const changed of [{ id:'new' },{ name:'other' },{ host:'192.0.2.2' },{ port:1234 }])
      expect(retainedPeer(p,[{...p,...changed}])).toBeNull()
  })
  it('ignores stale asynchronous snapshots', () => {
    expect(snapshotAfter(s,{...s,revision:4})).toBe(s)
    expect(snapshotAfter(s,{...s,revision:6})).not.toBe(s)
  })
})
