import { act } from 'react'
import { vi } from 'vitest'
import type { Change, Snapshot } from '../../src/generated/contracts'
import type { SharePort } from '../../src/platform/port'
import { initialSnapshot } from '../../src/session/snapshot'
import { desktop } from './hosts'

export function sessionPort(initial: SharePort['initial'] = desktop) {
  const state = initialSnapshot(initial, 'Test')
  state.revision = 0
  state.sendId = 1
  state.available = true
  state.actions.locked = false
  const request = vi.fn<SharePort['request']>(async () => ({ ...state }))
  const callbacks = new Set<(event: Change) => void>()
  const subscribe = vi.fn<SharePort['subscribe']>(async receive => {
    callbacks.add(receive)
    return () => { callbacks.delete(receive) }
  })
  async function publish(update: Partial<Snapshot>) {
    Object.assign(state, update)
    state.revision++
    await act(async () => {
      for (const callback of callbacks) callback({ type: 'state', data: { ...state } })
    })
  }
  return { port: { initial, subscribe, request }, state, publish, callbacks }
}
