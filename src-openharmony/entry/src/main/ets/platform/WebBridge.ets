import { webview } from '@kit.ArkWeb'
import native from 'libhwshare.so'
import { ARK_DELIVER, ARK_PROXY, Change, ChangeType, ErrorCode, IpcError, Message, Method, Op, Reply, failure, isMessage } from './Action'
import { choose } from './Documents'
import { listInbox, request } from './Native'
import { session } from './Session'

export const PAGE = 'resource://rawfile/web/index.html'

// Explicit allowlist. New shared operations are unavailable until reviewed here.
const MOBILE_ACTIONS: Op[] = [
  Op.Snapshot, Op.SetSharing, Op.Scan, Op.Peers, Op.ClearFiles, Op.Cancel, Op.ClearHistory,
  Op.Remove, Op.Send, Op.Answer, Op.SaveName
]

// The proxy publishes only post(). Never expose N-API, document handles,
// executable script strings or arbitrary paths to the page.
export class WebBridge {
  private controller: webview.WebviewController
  private generation: number = 0
  private trusted: boolean = false
  private subscribed: boolean = false
  private listening: boolean = false
  private subscription: number = 0
  private interrupted: boolean = false
  private notifying: boolean = false
  private visibilityChanged: () => void = () => {
    if (this.interrupted) {
      this.notifyDisconnect()
      return
    }
    try {
      this.updateSubscription()
      // ArkWeb may still be restoring its URL when the Ability becomes active.
      if (session.active && this.subscribed && !this.listening) this.disconnect(this.generation)
    } catch {
      this.disconnect(this.generation)
    }
  }

  constructor(controller: webview.WebviewController) {
    this.controller = controller
  }

  attach(): void {
    session.onVisibility = this.visibilityChanged
  }

  navigate(url: string): void {
    this.generation++
    this.trusted = url === PAGE
    this.subscribed = false
    this.interrupted = false
    this.notifying = false
    this.updateSubscription()
  }

  detach(): void {
    this.navigate('')
    if (session.onVisibility === this.visibilityChanged) session.onVisibility = undefined
    try {
      this.controller.deleteJavaScriptRegister(ARK_PROXY)
    } catch {
      // The controller can already be detached during Ability destruction.
    }
  }

  private current(generation: number): boolean {
    if (!this.trusted || generation !== this.generation || !session.context ||
      session.onVisibility !== this.visibilityChanged) return false
    try {
      return this.controller.getUrl() === PAGE
    } catch {
      return false
    }
  }

  private disconnect(generation: number): void {
    if (generation !== this.generation || !this.subscribed) return
    // Revoke queued calls and picker grants before another handshake can succeed.
    this.generation++
    this.subscribed = false
    this.interrupted = true
    try {
      this.updateSubscription()
    } catch {
      // A shutting-down runtime may already have released the listener.
    }
    this.notifyDisconnect()
  }

  // Only retry the disconnect signal, never a command, grant or old snapshot.
  // Another foreground transition or page request can restart the bounded retries.
  private async notifyDisconnect(): Promise<void> {
    if (!this.interrupted || this.notifying || !session.active) return
    this.notifying = true
    const generation = this.generation
    const error: IpcError = { code: ErrorCode.Unavailable, message: '本地服务连接已中断，请重试连接。' }
    const event: Change = { type: ChangeType.Error, data: error }
    for (const delay of [0, 100, 250, 500, 1000, 2000]) {
      if (delay > 0) await new Promise<void>((resolve) => { setTimeout(() => resolve(), delay) })
      if (generation !== this.generation) return
      if (!session.active) break
      try {
        await this.deliver(event, generation)
        if (generation !== this.generation) return
        this.interrupted = false
        break
      } catch {
        if (generation !== this.generation) return
      }
    }
    this.notifying = false
  }

  post(message: string): void {
    if (typeof message !== 'string' || message.length > 262144) return
    const generation = this.generation
    // A queued start must not restart sharing after a background/resume cycle.
    const sessionGeneration = session.generation
    // Return from the synchronous JS proxy before calling the Web controller.
    setTimeout(() => {
      this.dispatch(message, generation, sessionGeneration).catch(() => {})
    }, 0)
  }

  private async dispatch(payload: string, generation: number, sessionGeneration: number): Promise<void> {
    if (generation !== this.generation) return
    if (this.interrupted) return this.notifyDisconnect()
    if (!this.current(generation)) return this.disconnect(generation)
    const message = JSON.parse(payload) as Message
    if (!message || !Number.isSafeInteger(message.id) || message.id < 0) return
    let reply: Reply
    try {
      if (!isMessage(message)) {
        reply = failure(ErrorCode.InvalidRequest, '请求无效。')
      } else if (!session.active || sessionGeneration !== session.generation) {
        reply = failure(ErrorCode.Inactive, '请在应用前台操作。')
      } else if (message.method === Method.Subscribe) {
        this.subscribed = true
        this.updateSubscription()
        reply = { data: this.listening }
      } else if (!this.listening) {
        reply = failure(ErrorCode.Inactive, '请在应用前台操作。')
      } else if (message.method === Method.ListInbox) {
        reply = await listInbox()
      } else if (message.method === Method.Request && message.action) {
        const action = message.action
        if (action.op === Op.Pick || action.op === Op.Export) {
          reply = await choose(action, () => session.active && this.current(generation))
        } else if (MOBILE_ACTIONS.includes(action.op)) {
          reply = await request(action)
        } else {
          reply = failure(ErrorCode.Unsupported, '当前设备不支持此操作。')
        }
      } else {
        reply = failure(ErrorCode.Unsupported, '当前设备不支持此操作。')
      }
    } catch {
      if (message.method === Method.Subscribe) this.subscribed = false
      reply = failure(ErrorCode.Internal, '本地操作失败，请重试。')
    }
    reply.id = message.id
    // A missing reply can otherwise leave a send or file picker pending for hours.
    await this.deliver(reply, generation).catch(() => this.disconnect(generation))
  }

  private async deliver(value: Reply | Change, generation: number): Promise<void> {
    if (!this.current(generation)) throw new Error('Page unavailable')
    // Encode the whole payload as a JS string literal. Device names and file
    // names are untrusted data, even when returned by the local Rust core.
    const literal = JSON.stringify(JSON.stringify(value))
      .split('\u2028').join('\\u2028').split('\u2029').join('\\u2029')
    await this.controller.runJavaScript('window.' + ARK_DELIVER + '(' + literal + ');')
  }

  private updateSubscription(): void {
    const generation = this.generation
    const enabled = this.subscribed && session.active && this.current(generation)
    if (this.listening === enabled) return
    const id = ++this.subscription
    if (!enabled) {
      this.listening = false
      if (session.onVisibility === this.visibilityChanged) native.unsubscribe()
      return
    }

    // Native callbacks carry no user data. Only the current foreground page
    // may drain the coalesced snapshot and bounded notice queue.
    const active = (): boolean => {
      if (!this.listening || id !== this.subscription || !session.active) return false
      if (this.current(generation)) return true
      // Rust coalesces wakes until drain(). A skipped wake must release this listener.
      this.disconnect(generation)
      return false
    }
    let pending: boolean = false
    let draining: boolean = false
    const flush = async (): Promise<void> => {
      if (draining) return
      draining = true
      try {
        while (pending && active()) {
          pending = false
          const events = JSON.parse(native.drain()) as Change[]
          for (const event of events) {
            if (!active()) return
            // Notices are best effort, but a lost snapshot can leave stale controls enabled.
            await this.deliver(event, generation).catch(() => {
              if (event.type === ChangeType.State && active()) this.disconnect(generation)
            })
          }
        }
      } finally {
        draining = false
      }
    }
    native.subscribe(() => {
      if (!active()) return
      pending = true
      flush().catch(() => {
        if (active()) this.disconnect(generation)
      })
    })
    this.listening = true
  }
}
