import { expect, it, vi } from 'vitest'
import { nativeServices, type SharePort } from '../../src/platform/port'
import { createTestPort } from '../fixtures/hosts'

it('exposes only registered services and initializes the window lazily', () => {
  const controls = {
    isMaximized: async () => false,
    minimize: async () => {},
    toggleMaximize: async () => {},
    close: async () => {},
  }
  const bridge: SharePort = {
    ...createTestPort({ platform: 'linux', mobile: false }),
    controls: vi.fn(() => controls),
    autostart: async () => false,
    listInbox: async () => [],
  }
  const services = { autostart: false, inbox: true, folders: false, dragDrop: false, windowControls: false }
  expect(nativeServices(bridge, services)).toEqual({
    listInbox: bridge.listInbox, autostart: undefined, controls: undefined,
  })
  expect(bridge.controls).not.toHaveBeenCalled()
  expect(nativeServices(bridge, { ...services, windowControls: true, autostart: true, inbox: false })).toEqual({
    listInbox: undefined, autostart: bridge.autostart, controls,
  })
  expect(bridge.controls).toHaveBeenCalledOnce()
  expect(nativeServices({ ...bridge, listInbox: undefined }, services).listInbox).toBeUndefined()
})
