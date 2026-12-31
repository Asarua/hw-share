import { expect, it, vi } from 'vitest'
import { createCommands } from '../../src/session/commands'

it('sends the selected peer ID and the approved file IDs in order', async () => {
  const run = vi.fn(async () => {})
  const commands = createCommands(run)
  await commands.send(
    1,
    { id: 'peer', host: '192.0.2.1', name: 'Phone', kind: 'phone', port: 5684 },
    [{ id: 'b', name: 'second.txt', size: 2 }, { id: 'a', name: 'first.txt', size: 1 }],
  )
  expect(run).toHaveBeenCalledExactlyOnceWith({ op: 'send', sendId: 1, peerId: 'peer', fileIds: ['b', 'a'] })
})

it('refuses acceptance after expiry even if the dialog has not yet updated', async () => {
  const run = vi.fn(async () => {})
  const commands = createCommands(run)
  await commands.answer({
    offerId: 'once', name: 'Phone', host: '192.0.2.1', count: 1, bytes: 5, expiresAt: Date.now() - 1,
  }, true)
  expect(run).toHaveBeenCalledExactlyOnceWith({ op: 'answer', offerId: 'once', accept: false })
})
