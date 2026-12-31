// @vitest-environment jsdom
import { act } from 'react'
import { expect, it } from 'vitest'
import App from '../../../src/app/App'
import type { Snapshot } from '../../../src/generated/contracts'
import { desktop, mobile } from '../../fixtures/hosts'
import { render } from '../../fixtures/render'
import { sessionPort } from '../../fixtures/session'

it.each([desktop, mobile])('keeps the recipient and waiting status until progress starts on $platform', async initial => {
  const { port, state, publish } = sessionPort(initial)
  const peer = { id: 'a', host: '192.0.2.1', name: initial.mobile ? '' : 'Phone A', kind: 'phone', port: 5684 } as const
  state.running = state.actions.canSend = true
  state.peers = [peer]
  state.files = [{ id: 'item', name: 'out.txt', size: 4 }]
  const root = await render(<App port={port} productName="Test" />)
  let finish!: (snapshot: Snapshot) => void
  port.request.mockImplementationOnce(() => new Promise(resolve => { finish = resolve }))
  await act(async () => root.querySelector<HTMLButtonElement>('.device')!.click())
  await act(async () => root.querySelector<HTMLButtonElement>('.send')!.click())
  const locked = { ...state.actions, locked: true, canSend: false }
  await publish({ sending: true, actions: locked, peers: [] })
  expect(root.querySelector('.recipient strong')?.textContent).toBe(peer.name || peer.host)
  expect(root.querySelector('.activity')?.textContent).toContain('等待对方接收')
  expect(root.querySelector('.send')?.textContent).toContain('等待对方接收')
  expect(root.textContent).not.toContain('正在发送')

  await publish({ sendProgress: { direction: 'send', name: 'Phone A', file: 'out.txt', bytes: 1, total: 4, speed: 1 } })
  expect(root.querySelector('.send')?.textContent).toContain('正在发送')
  expect(root.textContent).not.toContain('等待对方接收')
  await publish({ sending: false, sendId: 2, sendProgress: null })
  expect(root.querySelector('.recipient')?.textContent).toContain('尚未选择设备')
  await publish({ sending: true })
  expect(root.querySelector('.recipient strong')?.textContent).toBe('设备名称未知')
  await act(async () => finish({ ...state }))
})

it.each([desktop, mobile])('can cancel a send while receiving another file on $platform', async initial => {
  const { port, state, publish } = sessionPort(initial)
  state.running = state.sending = state.actions.locked = true
  state.receiveProgress = { direction: 'recv', name: 'Phone', file: 'in.txt', bytes: 2, total: 8, speed: 1 }
  const root = await render(<App port={port} productName="Test" />)
  expect(root.textContent).toContain('等待对方接收')
  expect(root.textContent).toContain('in.txt')
  expect(root.querySelector('.activity button')?.textContent).toBe('取消发送')
  await publish({ sendProgress: { direction: 'send', name: 'Laptop', file: 'out.txt', bytes: 3, total: 4, speed: 2 } })
  expect(root.querySelector<HTMLProgressElement>('progress[aria-label="发送进度"]')?.value).toBe(0.75)
  expect(root.querySelector<HTMLProgressElement>('progress[aria-label="接收进度"]')?.value).toBe(0.25)
  expect(root.querySelector('.recipient')?.textContent).toContain('Laptop')
  await act(async () => root.querySelector<HTMLButtonElement>('.activity button')!.click())
  expect(port.request).toHaveBeenCalledWith({ op: 'cancel', sendId: 1 })
  await publish({ sending: false, sendProgress: null })
  expect(root.querySelector('.activity button')).toBeNull()
  expect(root.querySelector('.activity')?.textContent).toContain('in.txt')
})

it('delivers a new decision before the previous reply, without replaying a failed acceptance', async () => {
  const { port, state, publish } = sessionPort()
  const offer = (id: string) => ({
    offerId: id, name: id, host: '192.0.2.1', count: 1, bytes: 1, expiresAt: Date.now() + 30_000,
  })
  state.running = true
  state.offer = offer('A')
  const root = await render(<App port={port} productName="Test" />)
  let release!: (snapshot: Snapshot) => void
  const delayed = new Promise<Snapshot>(resolve => { release = resolve })
  port.request.mockImplementationOnce(() => delayed)
  const click = async (choice: 'primary' | 'subtle') => {
    await act(async () => root.querySelector<HTMLButtonElement>('dialog .' + choice)!.click())
  }
  await click('subtle')
  const oldState = { ...state, offer: null }
  await publish({ offer: offer('B') })
  port.request.mockRejectedValueOnce(new Error('请重试'))
  await click('primary')
  expect(root.querySelector('dialog [role="alert"]')?.textContent).toBe('请重试')
  await act(async () => release(oldState))
  expect(root.querySelector('dialog strong')?.textContent).toBe('B')
  port.request.mockResolvedValueOnce({ ...state, offer: null, revision: state.revision + 1 })
  await click('subtle')
  expect(root.querySelector('dialog')).toBeNull()
  expect(port.request.mock.calls.map(([a]) => a).filter(a => a.op === 'answer')).toEqual([
    { op: 'answer', offerId: 'A', accept: false },
    { op: 'answer', offerId: 'B', accept: true },
    { op: 'answer', offerId: 'B', accept: false },
  ])
})

it.each([desktop, mobile])('sends a new selection while an earlier response is delayed on $platform', async initial => {
  const { port, state, publish } = sessionPort(initial)
  const peer = { id: 'a', host: '192.0.2.1', name: 'A', kind: 'phone', port: 5684 } as const
  state.running = state.actions.canSend = true
  state.peers = [peer]
  state.files = [{ id: 'first', name: 'one.txt', size: 1 }]
  const root = await render(<App port={port} productName="Test" />)
  const choose = () => act(async () => root.querySelector<HTMLButtonElement>('.device')!.click())
  const send = () => root.querySelector<HTMLButtonElement>('.send')!
  const delayed = () => {
    let finish!: (snapshot: Snapshot | PromiseLike<Snapshot>) => void
    const reply = new Promise<Snapshot>(resolve => { finish = resolve })
    port.request.mockImplementationOnce(() => reply)
    return finish
  }

  const first = delayed()
  await choose()
  await act(async () => send().click())
  const previous = { ...state }
  // The native event stream can coalesce all intermediate progress updates.
  await publish({
    sendId: 2, peers: [{ ...peer, id: 'b', name: 'B', host: '192.0.2.2' }],
    files: [{ id: 'second', name: 'two.txt', size: 2 }],
  })
  const second = delayed()
  await choose()
  expect(send().disabled).toBe(false)
  await act(async () => send().click())
  await act(async () => first(initial.mobile ? Promise.reject(new Error('旧任务已超时')) : previous))
  expect(root.querySelector('[role="alert"]')).toBeNull()
  await choose()
  expect(send().disabled).toBe(true)
  expect(root.querySelector('.recipient')?.textContent).toContain('B')
  await act(async () => second({ ...state, sendId: 3, files: [], revision: state.revision + 1 }))
  expect(port.request.mock.calls.map(([a]) => a).filter(a => a.op === 'send')).toEqual([
    { op: 'send', sendId: 1, peerId: 'a', fileIds: ['first'] },
    { op: 'send', sendId: 2, peerId: 'b', fileIds: ['second'] },
  ])
})
