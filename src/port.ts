import { productName } from '../src-tauri/tauri.conf.json'
import { name as appEvent } from '../package.json'
import { invoke, isTauri } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import type { Action, Snapshot, ShareFile } from './model'

export { productName }

type Change =
  | { type: 'state'; data: Snapshot }
  | { type: 'drag'; data: boolean }
  | { type: 'error' | 'notice'; data: string }

export interface SharePort {
  autostart(enabled?: boolean): Promise<boolean>
  listInbox(): Promise<ShareFile[]>
  request(action: Action): Promise<Snapshot>
  subscribe(receive: (value: Change) => void): Promise<UnlistenFn>
}

export const port: SharePort = isTauri() ? {
  autostart: enabled => invoke('autostart', { enabled }),
  listInbox: () => invoke('list_inbox'),
  request: action => invoke('request', { action }),
  subscribe: receive => listen<Change>(appEvent, e => receive(e.payload)),
} : {
  autostart: async () => { throw new Error('仅桌面客户端支持登录时自动启动。') },
  listInbox: async () => { throw new Error('请在客户端查看收件箱。') },
  request: async () => { throw new Error(`请使用 ${productName} 客户端进行文件传输。`) },
  subscribe: async () => () => {},
}
