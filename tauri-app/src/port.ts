import { invoke, isTauri } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import type { Action, Snapshot } from './model'

type Change =
  | { type: 'state'; data: Snapshot }
  | { type: 'drag'; data: boolean }
  | { type: 'error' | 'notice'; data: string }

export interface SharePort {
  request(action: Action): Promise<Snapshot>
  subscribe(receive: (value: Change) => void): Promise<UnlistenFn>
}

export const port: SharePort = isTauri() ? {
  request: action => invoke('request', { action }),
  subscribe: receive => listen<Change>('fenxiang', e => receive(e.payload)),
} : {
  request: async () => { throw new Error('请使用 Fenxiang 客户端进行文件传输。') },
  subscribe: async () => () => {},
}
