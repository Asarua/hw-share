import { describe, expect, it } from 'vitest'
import type { Peer } from '../../../src/generated/contracts'
import { selectionFor } from '../../../src/features/share/selection'

const peer: Peer = { id: '1', name: 'Phone', host: '192.0.2.1', port: 5684, kind: 'phone' }
const actions = { locked: false, canSend: true, canScan: true, canConfigure: false }

describe('explicit device selection', () => {
  it('never selects the only nearby device automatically', () => {
    const state = { actions, peers: [peer] }
    expect(selectionFor(state, null)).toEqual({ selected: null, recipient: null })
    expect(selectionFor(state, { ...peer }).recipient).toBe(peer)
  })

  it('keeps a valid selection while native sending is disabled', () => {
    const state = { actions: { ...actions, canSend: false }, peers: [peer] }
    expect(selectionFor(state, peer)).toEqual({ selected: peer, recipient: null })
  })

  it('rejects ambiguous, missing or changed peers', () => {
    const changes: Partial<Peer>[] = [
      { id: 'new' }, { name: 'other' }, { host: '192.0.2.2' }, { port: 1234 }, { kind: 'tablet' },
    ]
    for (const peers of [[], [peer, peer], ...changes.map(change => [{ ...peer, ...change }])]) {
      expect(selectionFor({ actions, peers }, peer)).toEqual({ selected: null, recipient: null })
    }
  })
})
