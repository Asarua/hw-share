import { afterEach, expect, expectTypeOf, it, vi } from 'vitest'
import type { Action, Message, Snapshot } from '../../src/generated/contracts'
import { createOpenHarmonyPort, createPort, type ArkWebHost } from '../../src/platform/openharmony'

const initial: Snapshot = {
  actions: { locked: false, canScan: false, canSend: false, canConfigure: true },
  capabilities: { autostart: false, inbox: true, folders: false, dragDrop: false, windowControls: false },
  platform: 'openharmony', mobile: true, available: true, tray: false, traySupported: false,
  running: false, busy: false, sending: false, sendId: 0, name: 'Test', saveDir: '',
  peers: [], files: [], pendingImports: 0, offer: null, sendProgress: null, receiveProgress: null, history: [], revision: 0,
}

function bridge() {
  const sent: Message[] = []
  const proxy = { post: (message: string) => { sent.push(JSON.parse(message)) } }
  const host: ArkWebHost = { hwShare: proxy }
  const port = createOpenHarmonyPort(host)
  const deliver = (value: unknown) => host.__hwShareDeliver!(JSON.stringify(value))
  return { host, port, proxy, sent, deliver }
}

afterEach(() => { vi.useRealTimers(); vi.unstubAllGlobals() })

it('exposes the same entry point as Tauri without importing its runtime', () => {
  expectTypeOf(createPort).toEqualTypeOf<typeof import('../../src/platform/tauri').createPort>()
  const host: ArkWebHost = {}
  vi.stubGlobal('window', host)
  const port = createPort('HW Share')
  expect(port.initial).toEqual({ platform: 'openharmony', mobile: true })
  expect(host.__hwShareDeliver).toBeTypeOf('function')
})

it('starts in mobile mode and waits for a delayed ArkWeb proxy before the handshake', async () => {
  vi.useFakeTimers()
  const { host, port, sent, deliver, proxy } = bridge()
  expect(port.initial).toEqual({ platform: 'openharmony', mobile: true })
  expect(port.controls).toBeUndefined()
  expect(port.autostart).toBeUndefined()
  delete host.hwShare
  const receive = vi.fn()
  const subscribed = port.subscribe(receive)
  await vi.advanceTimersByTimeAsync(150)
  expect(sent).toHaveLength(0)
  host.hwShare = proxy
  await vi.advanceTimersByTimeAsync(100)
  expect(sent).toEqual([{ id: 1, method: 'subscribe' }])
  deliver({ id: 1, data: true })
  const stop = await subscribed
  await vi.advanceTimersByTimeAsync(20_000)
  expect(sent).toHaveLength(1)
  for (const message of [{ type: 'state', data: initial }, { type: 'notice', data: 'done' }, { type: 'error', data: { code: 'operationFailed', message: 'failed' } }]) {
    deliver(message)
    expect(receive).toHaveBeenLastCalledWith(message)
  }
  stop()
  deliver({ type: 'state', data: initial })
  expect(receive).toHaveBeenCalledTimes(3)
})

it('correlates out-of-order replies including native errors and inbox results', async () => {
  const { port, sent, deliver } = bridge()
  const action: Action = { op: 'send', sendId: 1, fileIds: ['f'], peerId: 'p' }
  const pending = port.request(action)
  const cancel = port.request({ op: 'cancel', sendId: 1 })
  const inbox = port.listInbox()
  expect(sent).toEqual([
    { id: 1, method: 'request', action }, { id: 2, method: 'request', action: { op: 'cancel', sendId: 1 } },
    { id: 3, method: 'listInbox' },
  ])
  const files = [{ id: 'a', name: '收到.txt', size: 82 }]
  deliver({ id: 3, data: files })
  deliver({ id: 2, data: initial })
  deliver({ id: 1, error: { code: 'operationFailed', message: '已取消发送。' } })
  await expect(pending).rejects.toThrow('已取消发送。')
  await expect(cancel).resolves.toEqual(initial)
  await expect(inbox).resolves.toEqual(files)
})

it('ignores malformed events and rejects replies that could activate desktop UI', async () => {
  const { host, port, deliver } = bridge()
  const receive = vi.fn()
  const subscribed = port.subscribe(receive)
  deliver({ id: 1, data: true })
  const stop = await subscribed
  host.__hwShareDeliver!('{')
  const desktop = { ...initial, platform: 'linux', mobile: false }
  const forged = ['autostart', 'folders', 'dragDrop', 'windowControls']
    .map(key => ({ ...initial, capabilities: { ...initial.capabilities, [key]: true } }))
  for (const data of [desktop, null, ...forged, { ...initial, capabilities: {} }, { ...initial, saveDir: '/private' },
    { ...initial, files: [{ id: '1', name: 'file', size: 1, path: '/private' }] },
    { ...initial, peers: [{ id: '1', name: 'phone', host: 'local', port: 65536, kind: 'phone' }] },
    { ...initial, history: [{ id: '1', name: 'file', bytes: 1, count: 1, at: 8.65e15, direction: 'send', ok: true, error: null }] },
    { ...initial, files: [null] }, { ...initial, offer: { count: 1 } }]) {
    deliver({ type: 'state', data })
  }
  deliver({ type: 'notice', data: { bad: true } })
  deliver({ id: 999, type: 'state', data: initial })
  expect(receive).not.toHaveBeenCalled()
  const badSnapshot = port.request({ op: 'snapshot' })
  deliver({ id: 2, data: desktop })
  await expect(badSnapshot).rejects.toThrow('状态无效')
  const badFiles = port.listInbox()
  deliver({ id: 3, data: [{ name: 'file', size: 0 }] })
  await expect(badFiles).rejects.toThrow('收件箱数据无效')
  stop()
})

it('never replays a timed-out mutation or attributes its late reply to a new request', async () => {
  vi.useFakeTimers()
  const { port, sent, deliver } = bridge()
  const pending = expect(port.request({ op: 'setSharing', enabled: true })).rejects.toThrow('超时')
  await vi.advanceTimersByTimeAsync(16_000)
  await pending
  expect(sent).toEqual([{ id: 1, method: 'request', action: { op: 'setSharing', enabled: true } }])
  const latest = port.request({ op: 'snapshot' })
  deliver({ id: 1, data: { ...initial, running: true } })
  deliver({ id: 2, data: initial })
  await expect(latest).resolves.toEqual(initial)
  expect(vi.getTimerCount()).toBe(0)
})

it('retries a failed subscription only when the caller starts a new one', async () => {
  const { port, sent, deliver } = bridge()
  const first = vi.fn()
  const rejected = port.subscribe(first)
  deliver({ id: 1, data: null })
  await expect(rejected).rejects.toMatchObject({ code: 'invalidResponse' })
  const second = vi.fn()
  const next = port.subscribe(second)
  deliver({ id: 2, data: true })
  const stop = await next
  deliver({ type: 'drag', data: true })
  deliver({ type: 'state', data: initial })
  expect(first).not.toHaveBeenCalled()
  expect(second).toHaveBeenCalledOnce()
  expect(sent).toEqual([{ id: 1, method: 'subscribe' }, { id: 2, method: 'subscribe' }])
  stop()
})

it('shares one handshake while listeners remain and renews it once the last listener leaves', async () => {
  const { port, sent, deliver } = bridge()
  const listener = vi.fn()
  const first = port.subscribe(listener)
  const second = port.subscribe(listener)
  deliver({ id: 1, data: true })
  const [stopFirst, stopSecond] = await Promise.all([first, second])
  stopFirst()
  deliver({ type: 'notice', data: 'active' })
  expect(listener).toHaveBeenCalledOnce()
  stopSecond()
  const fresh = port.subscribe(listener)
  deliver({ id: 2, data: true })
  const stop = await fresh
  expect(sent).toEqual([{ id: 1, method: 'subscribe' }, { id: 2, method: 'subscribe' }])
  stop()
})

it('invalidates a lost subscription without replaying pending commands or mistaking an ordinary reply for disconnect', async () => {
  vi.useFakeTimers()
  const { port, sent, deliver } = bridge()
  const lost = vi.fn()
  const message = { code: 'unavailable', message: '服务不可用' }
  const first = port.subscribe(vi.fn(), lost)
  deliver({ id: 1, data: true })
  const stop = await first
  const ordinary = port.listInbox()
  deliver({ id: 2, error: message })
  await expect(ordinary).rejects.toMatchObject(message)
  expect(lost).not.toHaveBeenCalled()
  const pending = port.request({ op: 'send', sendId: 1, peerId: 'phone', fileIds: ['f'] })
  const picker = port.request({ op: 'pick' })
  deliver({ type: 'error', data: message })
  await expect(pending).rejects.toMatchObject(message)
  await expect(picker).rejects.toMatchObject(message)
  expect(lost).toHaveBeenCalledExactlyOnceWith(message.message)
  const next = port.subscribe(vi.fn())
  stop()
  deliver({ id: 3, data: initial })
  deliver({ id: 4, data: initial })
  deliver({ id: 5, data: true })
  const off = await next
  expect(sent.map(item => item.method)).toEqual(['subscribe', 'listInbox', 'request', 'request', 'subscribe'])
  expect(vi.getTimerCount()).toBe(0)
  off()
})
