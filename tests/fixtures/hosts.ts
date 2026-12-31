import type { SharePort } from '../../src/platform/port'

export const desktop = { platform: 'windows', mobile: false } as const
export const mobile = { platform: 'openharmony', mobile: true } as const

export function createTestPort(initial: SharePort['initial']): SharePort {
  return {
    initial,
    request: async () => { throw new Error('Unexpected native request') },
    subscribe: async () => () => {},
  }
}
