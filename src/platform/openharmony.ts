import { ARK_DELIVER, ARK_POST, ARK_PROXY, isChange, isRecord, type Change, type Snapshot } from '../generated/contracts'
import { createClient, IpcFailure } from './ipc'
import type { SharePort } from './port'

export interface ArkWebHost {
  [ARK_PROXY]?: { [ARK_POST](message: string): void }
  [ARK_DELIVER]?: (payload: string) => void
}

declare global {
  interface Window extends ArkWebHost {}
}

interface Listener {
  receive: (change: Change) => void
  onDisconnect?: (message: string) => void
}

// Capabilities are host policy, independent of the shared wire format.
function mobileState(state: Snapshot) {
  const caps = state.capabilities
  return state.platform === 'openharmony' && state.mobile && !state.tray && !state.traySupported &&
    state.saveDir === '' && caps.inbox && !caps.autostart && !caps.folders && !caps.dragDrop && !caps.windowControls
}

export function createPort(_productName: string): SharePort {
  return createOpenHarmonyPort(window)
}

export function createOpenHarmonyPort(host: ArkWebHost): SharePort & Required<Pick<SharePort, 'listInbox'>> {
  const listeners = new Set<Listener>()
  const pending = new Map<number, (reply: unknown) => void>()
  let ready: Promise<boolean> | undefined

  host[ARK_DELIVER] = payload => {
    if (typeof payload !== 'string') return
    let message: unknown
    try { message = JSON.parse(payload) } catch { return }
    if (!isRecord(message)) return
    if ('id' in message) {
      if (typeof message.id === 'number') pending.get(message.id)?.(message)
      return
    }
    if (!isChange(message) || message.type === 'drag') return
    if (message.type === 'state' && !mobileState(message.data)) return
    // The bridge revokes this connection on a lost subscription or undeliverable
    // reply. Drop even long-running calls without replaying them on reconnect.
    if (message.type === 'error' && message.data.code === 'unavailable') {
      ready = undefined
      const dropped = [...listeners]
      listeners.clear()
      const error = new IpcFailure(message.data.code, message.data.message)
      pending.forEach(finish => finish(error))
      for (const { receive, onDisconnect } of dropped) {
        if (onDisconnect) onDisconnect(error.message)
        else receive(message)
      }
      return
    }
    listeners.forEach(listener => listener.receive(message))
  }

  const client = createClient(message => {
    const { id, method } = message
    const payload = JSON.stringify(message)
    const op = message.method === 'request' ? message.action.op : undefined
    // File pickers and transfers can outlive the time limit for a state query.
    const timeout = op === 'send' ? 24 * 60 * 60_000
      : op === 'pick' || op === 'export' ? 30 * 60_000 : 15_000
    return new Promise((resolve, reject) => {
      let retry: ReturnType<typeof setTimeout> | undefined
      const timer = setTimeout(() => finish(new IpcFailure('timeout', '等待本地服务响应超时。')), timeout)
      function finish(reply: unknown) {
        if (!pending.delete(id)) return
        clearTimeout(timer)
        clearTimeout(retry)
        if (reply instanceof IpcFailure) reject(reply)
        else resolve(reply)
      }
      pending.set(id, finish)
      // Only retry the read-only handshake when ArkWeb injects its proxy late.
      function post() {
        const bridge = host[ARK_PROXY]
        if (method === 'subscribe') retry = setTimeout(post, bridge ? 1000 : 100)
        else if (!bridge) return finish(new IpcFailure('unavailable', '无法连接本地传输服务。'))
        try { bridge?.[ARK_POST](payload) } catch {
          if (method !== 'subscribe') finish(new IpcFailure('unavailable', '无法发送请求到本地传输服务。'))
        }
      }
      post()
    })
  })

  return {
    initial: { platform: 'openharmony', mobile: true },
    async subscribe(receive, onDisconnect) {
      const listener = { receive, onDisconnect }
      listeners.add(listener)
      const handshake = ready ??= client.subscribe()
      function stop() {
        if (listeners.delete(listener) && !listeners.size) ready = undefined
      }
      try {
        if (!await handshake || handshake !== ready) throw new IpcFailure('inactive', '本地服务未开启订阅。')
        return stop
      } catch (error) {
        stop()
        throw error
      }
    },
    listInbox: client.listInbox,
    async request(action) {
      const state = await client.request(action)
      if (!mobileState(state)) throw new IpcFailure('invalidResponse', '本地服务返回的状态无效。')
      return state
    },
  }
}
