import { expect, it, vi } from 'vitest'
import { createPort as createTauriPort } from '../../src/platform/tauri'

const { invoke, listen } = vi.hoisted(() => ({ invoke: vi.fn(), listen: vi.fn() }))
vi.mock('@tauri-apps/api/core', () => ({ isTauri: () => true, invoke }))
vi.mock('@tauri-apps/api/event', () => ({ listen }))
vi.mock('@tauri-apps/api/window', () => ({ getCurrentWindow: vi.fn() }))

it('sends Tauri calls through the shared command and keeps native subscriptions local', async () => {
  const port = createTauriPort('Test')
  invoke.mockResolvedValueOnce({ id: 1, data: false }).mockResolvedValueOnce({ id: 2, data: true })
    .mockResolvedValueOnce({ id: 3, error: { code: 'unsupported', message: 'unsupported' } })
    .mockResolvedValueOnce({ id: 4, error: { code: 'busy', message: 'busy' } })
  await expect(port.autostart!()).resolves.toBe(false)
  await expect(port.autostart!(true)).resolves.toBe(true)
  await expect(port.listInbox!()).rejects.toMatchObject({ code: 'unsupported' })
  await expect(port.request({ op: 'setSharing', enabled: false })).rejects.toMatchObject({ code: 'busy' })
  expect(invoke.mock.calls).toEqual([
    ['ipc', { message: { id: 1, method: 'autostart' } }, undefined],
    ['ipc', { message: { id: 2, method: 'autostart', enabled: true } }, undefined],
    ['ipc', { message: { id: 3, method: 'listInbox' } }, undefined],
    ['ipc', { message: { id: 4, method: 'request', action: { op: 'setSharing', enabled: false } } }, undefined],
  ])
  const receive = vi.fn()
  const stop = vi.fn()
  listen.mockResolvedValueOnce(stop)
  const off = await port.subscribe(receive)
  const [event, dispatch] = listen.mock.calls[0]
  expect(event).toBe('hw-share')
  for (const payload of [
    { type: 'state', data: {} }, { type: 'drag', data: 'false' }, { type: 'error', data: 'oops' },
    { type: 'notice', data: 'done', id: 1 }, { type: 'drag', data: false },
  ]) dispatch({ payload })
  expect(receive).toHaveBeenCalledExactlyOnceWith({ type: 'drag', data: false })
  off()
  expect(stop).toHaveBeenCalledOnce()
  expect(invoke).toHaveBeenCalledTimes(4)
})
