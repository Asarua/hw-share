import { expect, it } from 'vitest'
import { initialSnapshot, snapshotAfter } from '../../src/session/snapshot'

it('starts locked without exposing native capabilities', () => {
  const state = initialSnapshot({ platform: 'openharmony', mobile: true }, 'HW Share')
  expect(state).toMatchObject({ mobile: true, platform: 'openharmony', name: 'HW Share', available: false })
  expect(state.actions).toEqual({ locked: true, canScan: false, canSend: false, canConfigure: false })
  expect(Object.values(state.capabilities).some(Boolean)).toBe(false)
})

it('ignores stale asynchronous snapshots', () => {
  const state = { ...initialSnapshot({ platform: 'linux', mobile: false }, 'Test'), revision: 5 }
  expect(snapshotAfter(state, { ...state, revision: 4 })).toBe(state)
  expect(snapshotAfter(state, { ...state, revision: 6 })).not.toBe(state)
})
