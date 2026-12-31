import { isTauri } from '@tauri-apps/api/core'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { isChange } from '../generated/contracts'
import { commands, events } from '../generated/tauri'
import { createClient, IpcFailure } from './ipc'
import type { SharePort } from './port'

export function createPort(productName: string): SharePort {
  const initial = { platform: 'web', mobile: false } as const
  if (!isTauri()) return {
    initial,
    request: async () => { throw new IpcFailure('unavailable', `请使用 ${productName} 客户端进行文件传输。`) },
    subscribe: async () => () => {},
  }
  const client = createClient(commands.ipc)
  let buttons: ReturnType<typeof getCurrentWindow> | undefined
  return {
    initial,
    controls: () => buttons ??= getCurrentWindow(),
    autostart: client.autostart,
    listInbox: client.listInbox,
    request: client.request,
    subscribe: receive => events.hwShare.listen(e => {
      if (isChange(e.payload)) receive(e.payload)
    }),
  }
}
