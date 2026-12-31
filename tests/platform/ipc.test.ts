import { expect, expectTypeOf, it, vi } from 'vitest'
import {
  isChange, isMessage, type Message, type Offer, type Progress, type RecordItem, type ShareFile, type Snapshot,
} from '../../src/generated/contracts'
import type { commands, events } from '../../src/generated/tauri'
import { createClient } from '../../src/platform/ipc'

it('binds every method to its result instead of accepting any valid reply', async () => {
  const send = vi.fn(async ({ id }: Message) => ({ id, data: false }))
  const client = createClient(send)
  await expect(client.autostart()).resolves.toBe(false)
  await expect(client.listInbox()).rejects.toMatchObject({ code: 'invalidResponse' })
  await expect(client.request({ op: 'snapshot' })).rejects.toMatchObject({ code: 'invalidResponse' })
  expect(send.mock.calls.map(([m]) => m.id)).toEqual([1, 2, 3])
})

it('rejects mismatched IDs, ambiguous envelopes and malformed errors', async () => {
  const error = { code: 'forbidden', message: '没有权限。' }
  for (const reply of [
    { id: 2, data: true }, { id: 1, data: true, error }, { id: 1, data: true, path: '/private' },
    { id: 1, error: 'legacy' }, { id: 1, error: { ...error, code: 'unknown' } },
    { id: 1, error: { ...error, message: 1 } }, { id: 1 }, null,
  ]) {
    const client = createClient(async () => reply)
    await expect(client.autostart(true)).rejects.toMatchObject({ code: 'invalidResponse' })
  }
  const client = createClient(async ({ id }) => ({ id, error }))
  await expect(client.autostart(true)).rejects.toMatchObject(error)
  expect(isChange({ type: 'error', data: error })).toBe(true)
  expect(isChange({ type: 'error', data: error.message })).toBe(false)
})

it('does not put native grants or unexpected fields on the wire', async () => {
  const send = vi.fn()
  const client = createClient(send)
  const action = { op: 'pick', fd: 9 } as const
  await expect(client.request(action)).rejects.toMatchObject({ code: 'invalidRequest' })
  expect(send).not.toHaveBeenCalled()
  expect(isMessage({ id: 1, method: 'import', files: [] })).toBe(false)
  expect(isMessage({ id: 1, method: 'autostart', enabled: null })).toBe(false)
  expect(isMessage({ id: 1, method: 'request', action: { op: 'setSharing' } })).toBe(false)
  expect(isMessage({ id: 1, method: 'request', action: { op: 'setSharing', enabled: 'false' } })).toBe(false)
  expect(isMessage({ id: 1, method: 'request', action: { op: 'send', sendId: 1, fileIds: [1], peerId: 'p' } })).toBe(false)
  const inbox = createClient(async ({ id }) => ({ id, data: [{ id: '1', name: 'ok', size: 1, fd: 9 }] }))
  await expect(inbox.listInbox()).rejects.toMatchObject({ code: 'invalidResponse' })
})

it('keeps raw transport failures out of user-facing messages', async () => {
  const client = createClient(async () => { throw new Error('/private/path') })
  await expect(client.listInbox()).rejects.toMatchObject({
    code: 'unavailable', message: '无法连接本地传输服务。',
  })
})

it('keeps the shared model aligned with the direction of the Tauri wire types', () => {
  type Input = Parameters<typeof commands.ipc>[0]
  type Login = Extract<Input, { method: 'autostart' }>
  type Event = Parameters<Parameters<typeof events.hwShare.listen>[0]>[0]['payload']
  expectTypeOf<Input>().toEqualTypeOf<Message>()
  expectTypeOf<Login['enabled']>().toEqualTypeOf<boolean | undefined>()
  expectTypeOf<{ id: number; method: 'autostart' }>().toExtend<Login>()
  expectTypeOf<Extract<Event, { type: 'state' }>['data']>().toEqualTypeOf<Snapshot>()
  expectTypeOf<Snapshot['offer']>().toEqualTypeOf<Offer | null>()
  expectTypeOf<Snapshot['sendProgress']>().toEqualTypeOf<Progress | null>()
  expectTypeOf<Snapshot['receiveProgress']>().toEqualTypeOf<Progress | null>()
  expectTypeOf<Progress['speed']>().toEqualTypeOf<number>()
  expectTypeOf<RecordItem['error']>().toEqualTypeOf<string | null>()
  expectTypeOf<keyof ShareFile>().toEqualTypeOf<'id' | 'name' | 'size'>()
})

it('rejects unsafe integer identifiers and file sizes after JSON decoding', async () => {
  const unsafe = Number.MAX_SAFE_INTEGER + 1
  expect(isMessage({ id: unsafe, method: 'subscribe' })).toBe(false)
  const client = createClient(async ({ id }) => ({ id, data: [{ id: 'f', name: 'a', size: unsafe }] }))
  await expect(client.listInbox()).rejects.toMatchObject({ code: 'invalidResponse' })
})
