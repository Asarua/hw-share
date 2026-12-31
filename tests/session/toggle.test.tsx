// @vitest-environment jsdom
import { act } from 'react'
import { expect, it } from 'vitest'
import App from '../../src/app/App'
import type { Snapshot } from '../../src/generated/contracts'
import { desktop, mobile } from '../fixtures/hosts'
import { render } from '../fixtures/render'
import { sessionPort } from '../fixtures/session'

it.each([desktop, mobile])('can stop sharing before the start reply arrives on $platform', async initial => {
  const { port, state, publish } = sessionPort(initial)
  const root = await render(<App port={port} productName="Test" />)
  const toggle = root.querySelector<HTMLButtonElement>('[aria-label="局域网共享"]')!
  const click = () => act(async () => toggle.click())
  const requests = () => port.request.mock.calls.map(([action]) => action).filter(a => a.op === 'setSharing')
  expect(requests()).toEqual([])
  let started!: (snapshot: Snapshot) => void
  port.request.mockImplementationOnce(() => new Promise(resolve => { started = resolve }))
  await click()
  await act(async () => root.querySelector<HTMLButtonElement>('.start')!.click())
  expect(requests()).toEqual([{ op: 'setSharing', enabled: true }])
  await publish({ busy: true, actions: { ...state.actions, locked: true } })
  expect(toggle.disabled).toBe(true)

  await publish({ running: true, busy: false, actions: { ...state.actions, locked: false, canScan: true } })
  const earlier = { ...state }
  expect(toggle.disabled).toBe(false)
  expect(toggle.getAttribute('aria-checked')).toBe('true')
  let stopped!: (snapshot: Snapshot) => void
  port.request.mockImplementationOnce(() => new Promise(resolve => { stopped = resolve }))
  await click()
  expect(requests()).toEqual([{ op: 'setSharing', enabled: true }, { op: 'setSharing', enabled: false }])
  await act(async () => started(earlier))
  await click()
  expect(requests()).toHaveLength(2)
  await act(async () => stopped({ ...state, running: false, revision: state.revision + 1 }))
  expect(toggle.getAttribute('aria-checked')).toBe('false')
})

it('can stop again after the tray restarts sharing before the earlier stop reply arrives', async () => {
  const { port, state, publish } = sessionPort()
  state.running = true
  const root = await render(<App port={port} productName="Test" />)
  const toggle = root.querySelector<HTMLButtonElement>('[aria-label="局域网共享"]')!
  const click = () => act(async () => toggle.click())
  let failFirst!: (error: Error) => void
  port.request.mockImplementationOnce(() => new Promise((_, reject) => { failFirst = reject }))
  await click()
  await click()
  await publish({ running: false })
  await publish({ running: true })
  port.request.mockResolvedValueOnce({ ...state, running: false, revision: state.revision + 1 })
  await click()
  await act(async () => failFirst(new Error('旧请求超时')))
  expect(port.request.mock.calls.map(([a]) => a).filter(a => a.op === 'setSharing')).toEqual([
    { op: 'setSharing', enabled: false }, { op: 'setSharing', enabled: false },
  ])
  expect(toggle.getAttribute('aria-checked')).toBe('false')
  expect(root.querySelector('[role="alert"]')).toBeNull()
})

it('applies the opposite tray setting and ignores a late failure from the first request', async () => {
  const { port, state, publish } = sessionPort()
  state.traySupported = true
  const root = await render(<App port={port} productName="Test" />)
  await act(async () => root.querySelector<HTMLButtonElement>('nav button:last-child')!.click())
  const tray = root.querySelector<HTMLButtonElement>('[aria-label="启用系统托盘"]')!
  let fail!: (error: Error) => void
  port.request.mockImplementationOnce(() => new Promise((_, reject) => { fail = reject }))
  await act(async () => tray.click())
  await publish({ tray: true })
  port.request.mockResolvedValueOnce({ ...state, tray: false, revision: state.revision + 1 })
  await act(async () => tray.click())
  await act(async () => fail(new Error('旧请求超时')))
  expect(port.request.mock.calls.map(([action]) => action).filter(a => a.op === 'setTray')).toEqual([
    { op: 'setTray', enabled: true }, { op: 'setTray', enabled: false },
  ])
  expect(tray.getAttribute('aria-checked')).toBe('false')
  expect(root.querySelector('[role="alert"]')).toBeNull()
})

it('keeps a second device name when the first save reply arrives late', async () => {
  const { port, state, publish } = sessionPort()
  state.actions.canConfigure = true
  const root = await render(<App port={port} productName="Test" />)
  await act(async () => root.querySelector<HTMLButtonElement>('nav button:last-child')!.click())
  const save = async (name: string) => {
    const field = root.querySelector<HTMLInputElement>('input[aria-label="设备名称"]')!
    await act(async () => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(field, name)
      field.dispatchEvent(new Event('input', { bubbles: true }))
    })
    await act(async () => root.querySelector<HTMLButtonElement>('button[type="submit"]')!.click())
  }
  let resolveFirst!: (value: Snapshot) => void
  port.request.mockImplementationOnce(() => new Promise(resolve => { resolveFirst = resolve }))
  await save('First')
  await publish({ name: 'First' })
  const first = { ...state }
  port.request.mockResolvedValueOnce({ ...state, name: 'Second', revision: state.revision + 1 })
  await save('Second')
  await act(async () => resolveFirst(first))
  expect(port.request.mock.calls.map(([a]) => a).filter(a => a.op === 'saveName')).toEqual([
    { op: 'saveName', name: 'First' }, { op: 'saveName', name: 'Second' },
  ])
  expect(root.querySelector('#name-hint')?.textContent).toContain('「Second」')
})
