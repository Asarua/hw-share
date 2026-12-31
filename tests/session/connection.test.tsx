// @vitest-environment jsdom
import { act } from 'react'
import { expect, it, vi } from 'vitest'
import App from '../../src/app/App'
import type { Message } from '../../src/generated/contracts'
import { createOpenHarmonyPort, type ArkWebHost } from '../../src/platform/openharmony'
import { initialSnapshot } from '../../src/session/snapshot'
import { mobile } from '../fixtures/hosts'
import { render } from '../fixtures/render'
import { sessionPort } from '../fixtures/session'

it('keeps sharing off across startup, login setting queries and reconnection', async () => {
  const { port, state } = sessionPort()
  state.capabilities.autostart = true
  const autostart = vi.fn(async (_enabled?: boolean) => true)
  let disconnect!: (message: string) => void
  port.subscribe.mockImplementation(async (_, onDisconnect) => {
    disconnect = onDisconnect!
    return () => {}
  })
  const root = await render(<App port={{ ...port, autostart }} productName="Test" />)
  const sharing = root.querySelector<HTMLButtonElement>('[aria-label="局域网共享"]')!
  expect(sharing.getAttribute('aria-checked')).toBe('false')
  expect(port.request).toHaveBeenCalledExactlyOnceWith({ op: 'snapshot' })

  await act(async () => root.querySelector<HTMLButtonElement>('nav button:last-child')!.click())
  expect(root.querySelector('[aria-label="登录时自动启动"]')?.getAttribute('aria-checked')).toBe('true')
  await act(async () => { window.dispatchEvent(new Event('focus')) })
  await act(async () => disconnect('连接中断'))
  expect(sharing.disabled).toBe(true)
  await act(async () => root.querySelector<HTMLButtonElement>('.unavailable button')!.click())
  expect(sharing.disabled).toBe(false)
  expect(sharing.getAttribute('aria-checked')).toBe('false')
  expect(autostart.mock.calls).toEqual([[undefined], [undefined], [undefined]])
  expect(port.request.mock.calls).toEqual([[{ op: 'snapshot' }], [{ op: 'snapshot' }]])
})

it('keeps frameless window controls and only retries initialization after a failed subscription', async () => {
  const { port, state, callbacks } = sessionPort()
  state.capabilities.windowControls = true
  port.subscribe.mockRejectedValueOnce(new Error('unavailable'))
  const buttons = {
    isMaximized: async () => false,
    minimize: vi.fn(async () => {}),
    toggleMaximize: async () => {},
    close: async () => {},
  }
  const root = await render(<App port={{ ...port, controls: () => buttons }} productName="Test" />)
  const toggle = root.querySelector<HTMLButtonElement>('[role="switch"]')!
  expect(toggle.disabled).toBe(true)
  expect(port.request).not.toHaveBeenCalled()
  await act(async () => root.querySelector<HTMLButtonElement>('[aria-label="最小化"]')!.click())
  expect(buttons.minimize).toHaveBeenCalledOnce()
  await act(async () => root.querySelector<HTMLButtonElement>('.unavailable button')!.click())
  expect(port.subscribe).toHaveBeenCalledTimes(2)
  expect(port.request).toHaveBeenCalledExactlyOnceWith({ op: 'snapshot' })
  expect(callbacks.size).toBe(1)
  expect(root.querySelector('.unavailable')).toBeNull()
  expect(toggle.disabled).toBe(false)
})

it('replaces a failed snapshot subscription on retry and ignores stale events', async () => {
  const { port, callbacks, state } = sessionPort(mobile)
  port.request.mockRejectedValueOnce(new Error('读取状态失败'))
  const root = await render(<App port={port} productName="Test" />)
  const [old] = callbacks
  expect(root.textContent).toContain('读取状态失败')
  expect(root.querySelector('.caption')).toBeNull()
  await act(async () => root.querySelector<HTMLButtonElement>('.unavailable button')!.click())
  expect(callbacks.size).toBe(1)
  expect(callbacks.has(old)).toBe(false)
  await act(async () => old({ type: 'state', data: { ...state, name: 'Stale', revision: 100 } }))
  expect(root.querySelector('.local-name')?.textContent).toBe('Test')
  expect(root.querySelector('.unavailable')).toBeNull()
  expect(port.request.mock.calls).toEqual([[{ op: 'snapshot' }], [{ op: 'snapshot' }]])
})

it('recovers from a failed snapshot when a live state event arrives', async () => {
  const { port, publish } = sessionPort(mobile)
  port.request.mockRejectedValueOnce(new Error('timeout'))
  const root = await render(<App port={port} productName="Test" />)
  expect(root.querySelector('.unavailable')).not.toBeNull()
  await publish({ name: 'Current' })
  expect(root.querySelector('.unavailable')).toBeNull()
  expect(root.querySelector('.local-name')?.textContent).toBe('Current')
  expect(port.subscribe).toHaveBeenCalledOnce()
})

it('locks stale UI when ArkWeb loses its subscription and retries only a new handshake and snapshot', async () => {
  const sent: Message[] = []
  const host: ArkWebHost = { hwShare: { post: raw => { sent.push(JSON.parse(raw)) } } }
  const port = createOpenHarmonyPort(host)
  const deliver = (message: unknown) => act(async () => host.__hwShareDeliver!(JSON.stringify(message)))
  const state = initialSnapshot(mobile, 'Test')
  state.available = state.capabilities.inbox = true
  state.actions.locked = false
  state.revision = 1
  const root = await render(<App port={port} productName="Test" />)
  await deliver({ id: 1, data: true })
  await deliver({ id: 2, data: state })
  const toggle = root.querySelector<HTMLButtonElement>('[role="switch"]')!
  expect(toggle.disabled).toBe(false)
  const offer = { offerId: 'old', count: 1, bytes: 1, name: 'Phone', host: '192.0.2.1', expiresAt: Date.now() + 30_000 }
  const active = { ...state, running: true, offer, revision: 2 }
  await deliver({ type: 'state', data: active })
  expect(root.querySelector('dialog')).not.toBeNull()
  await deliver({ type: 'error', data: { code: 'unavailable', message: '订阅失效' } })
  expect(root.querySelector('dialog')).toBeNull()
  expect(toggle.disabled).toBe(true)
  expect(root.querySelector('.unavailable')?.textContent).toContain('订阅失效')
  await act(async () => root.querySelector<HTMLButtonElement>('.unavailable button')!.click())
  await deliver({ id: 4, data: true })
  expect(toggle.disabled).toBe(true)
  await deliver({ id: 5, data: { ...state, name: 'Restored', revision: 3 } })
  await deliver({ id: 3, data: active }) // A late peer refresh must not restore consent.
  expect(toggle.disabled).toBe(false)
  expect(root.querySelector('dialog')).toBeNull()
  expect(root.querySelector('[role="alert"]')).toBeNull()
  expect(root.querySelector('.unavailable')).toBeNull()
  expect(root.querySelector('.local-name')?.textContent).toBe('Restored')
  expect(sent).toEqual([
    { id: 1, method: 'subscribe' },
    { id: 2, method: 'request', action: { op: 'snapshot' } },
    { id: 3, method: 'request', action: { op: 'peers' } },
    { id: 4, method: 'subscribe' },
    { id: 5, method: 'request', action: { op: 'snapshot' } },
  ])
})
