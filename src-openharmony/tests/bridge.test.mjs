import { readFileSync } from 'node:fs'
import { compileFunction } from 'node:vm'
import ts from 'typescript'
import { expect, test } from 'vitest'
import { createOpenHarmonyPort } from '../../src/platform/openharmony'
import { initialSnapshot } from '../../src/session/snapshot'

// Run the actual non-UI ArkTS modules against controlled picker, N-API and
// WebviewController doubles. This doesn't replace the SDK's HAP compilation.
function compile(name) {
  const file = new URL('../entry/src/main/ets/platform/' + name + '.ets', import.meta.url)
  const { outputText } = ts.transpileModule(readFileSync(file, 'utf8'), {
    compilerOptions: { target: ts.ScriptTarget.ES2020, module: ts.ModuleKind.CommonJS, esModuleInterop: true },
  })
  return compileFunction(outputText, ['exports', 'require', 'setInterval', 'clearInterval', 'setTimeout'])
}

const modules = ['Action', 'Native', 'Session', 'Documents', 'WebBridge'].map(name => [name, compile(name)])
const tick = () => new Promise(resolve => setImmediate(resolve))

function mount() {
  const h = {
    calls: [], replies: [], events: [], opened: [], closed: [], uris: [], visible: [], saves: [],
    drains: 0, subscriptions: 0,
    async respond(request) { return request.op === 'exportName' ? 'received.txt' : 'snapshot' },
    async select() { return h.uris },
    async save(options) { h.saves.push(options.newFileNames); return h.uris },
  }
  const mocks = {
    'libhwshare.so': {
      init() {},
      shutdown() {},
      foreground(active) { h.visible.push(active) },
      async call(raw) {
        const request = JSON.parse(raw)
        h.calls.push(request)
        if (h.nativeError) return JSON.stringify({ error: h.nativeError })
        return JSON.stringify({ data: await h.respond(request) })
      },
      subscribe(notify) {
        if (h.failSubscribe) throw new Error('Native subscription unavailable')
        h.subscriptions++
        h.notify = notify
        if (h.events.length) queueMicrotask(notify)
      },
      unsubscribe() { h.notify = undefined },
      drain() { h.drains++; return JSON.stringify(h.events.splice(0)) },
    },
    '@kit.CoreFileKit': {
      picker: {
        DocumentSaveOptions: class {},
        DocumentSelectOptions: class {},
        DocumentViewPicker: class {
          select() { return h.select() }
          save(options) { return h.save(options) }
        },
      },
      fileIo: {
        OpenMode: { READ_ONLY: 'r', WRITE_ONLY: 'w' },
        async open(uri, mode) {
          if (uri === 'private://revoked') throw new Error(uri)
          h.opened.push([uri, mode])
          return { fd: 10 + h.opened.length, name: 'file.txt' }
        },
        closeSync(file) { h.closed.push(file.fd) },
      },
    },
  }
  for (const [name, run] of modules) {
    run(mocks['./' + name] = {}, key => mocks[key],
      () => { throw new Error("Unexpected periodic timer") }, () => {}, queueMicrotask)
  }
  h.session = mocks['./Session'].session
  h.session.initialize({ filesDir: '/files', cacheDir: '/cache' })
  const { PAGE, WebBridge } = mocks['./WebBridge']
  h.url = PAGE
  h.bridge = new WebBridge({
    getUrl() {
      if (h.urlUnavailable) throw new Error('Webview resuming')
      return h.url
    },
    async runJavaScript(code) {
      if (h.rejectDelivery) throw new Error('Webview suspended')
      // Interpret exactly one JSON string argument, never execute web content.
      const match = /^window\.__hwShareDeliver\((.*)\);$/.exec(code)
      const payload = JSON.parse(match[1])
      h.replies.push(JSON.parse(payload))
      h.deliver?.(payload)
      if (h.holdDelivery) await h.holdDelivery
    },
  })
  h.bridge.attach()
  h.bridge.navigate(PAGE)
  let id = 0
  h.send = async message => {
    h.bridge.post(JSON.stringify({ id: ++id, ...message }))
    await tick()
  }
  h.post = (action, method = 'request') => h.send({ method, action })
  h.subscribe = () => h.post(undefined, 'subscribe')
  return h
}

function connectPage(h) {
  const host = { hwShare: { post: payload => h.bridge.post(payload) } }
  const port = createOpenHarmonyPort(host)
  h.deliver = host.__hwShareDeliver
  const snapshot = initialSnapshot(port.initial, 'Test')
  snapshot.revision = 1
  snapshot.capabilities.inbox = true
  h.respond = async () => snapshot
  return { port, snapshot }
}

test('round-trips the TypeScript client through the actual ArkTS page and native bindings', async () => {
  const h = mount()
  const { port } = connectPage(h)
  const events = []
  const stop = await port.subscribe(event => events.push(event))
  const files = [{ id: 'one', name: '文件.txt', size: 5 }]
  h.respond = async () => files
  await expect(port.listInbox()).resolves.toEqual(files)
  await expect(port.request({ op: 'setTray', enabled: true })).rejects.toMatchObject({ code: 'unsupported' })
  const error = { code: 'inactive', message: '稍后重试。' }
  h.nativeError = error
  await expect(port.request({ op: 'scan' })).rejects.toMatchObject(error)
  expect(h.calls).toEqual([{ op: 'listInbox' }, { op: 'request', action: { op: 'scan' } }])
  h.events.push({ type: 'error', data: error })
  h.notify()
  await tick()
  expect(events).toEqual([{ type: 'error', data: error }])
  stop()
  h.bridge.detach()
})

test('restricts calls to the subscribed foreground page and mobile operations', async () => {
  const h = mount()
  await h.post({ op: 'setSharing', enabled: true })
  await h.subscribe()
  await h.post({ op: 'import', files: [{ fd: 42 }] })
  h.session.visibility(false)
  expect(h.notify).toBeUndefined()
  await h.post({ op: 'scan' })
  h.session.visibility(true)
  await h.post(undefined, 'listInbox')
  h.url = 'https://example.invalid/'
  await h.post({ op: 'scan' })
  expect(h.visible).toEqual([false, true])
  expect(h.calls).toEqual([{ op: 'listInbox' }])
  expect(h.replies.map(r => r.id)).toEqual([1, 2, 3, 4, 5])
  expect(h.replies[1].data).toBe(true)
  expect(h.replies.map(r => r.error?.code)).toEqual(['inactive', undefined, 'invalidRequest', 'inactive', undefined])
})

test('rejects forged native requests, grants and malformed fields before opening a picker or calling Rust', async () => {
  const h = mount()
  await h.send({ method: 'subscribe', fd: 42 })
  expect(h.subscriptions).toBe(0)
  expect(h.replies[0].error.code).toBe('invalidRequest')
  await h.subscribe()
  h.select = () => { throw new Error('unexpected picker') }
  const files = [{ fd: 42, name: 'injected' }]
  const forged = [
    { op: 'import', files },
    { method: 'import', files },
    { method: 'listInbox', action: { op: 'scan' } },
    { method: 'request', action: { op: 'scan' }, fd: 42 },
    { method: 'request', action: { op: 'pick', files } },
    { method: 'request', action: { op: 'export', id: 'item', fd: 42 } },
    { method: 'request', action: { op: 'cancelExport', id: 'item' } },
    { method: 'request', action: { op: 'snapshot', path: '/private' } },
    { method: 'request', action: { op: 'export' } },
    { method: 'request', action: { op: 'answer', accept: 'true', offerId: 'offer' } },
    { method: 'request', action: { op: 'send', sendId: 1, peerId: 'peer', fileIds: ['item', 42] } },
    { method: 'request', action: null },
  ]
  for (const message of forged) await h.send(message)
  expect(h.replies.slice(2).map(r => r.error.code)).toEqual(forged.map(() => 'invalidRequest'))
  expect(h.calls).toEqual([])
  expect(h.opened).toEqual([])
  expect(h.saves).toEqual([])
})

test('enforces mobile permissions independently of valid shared commands', async () => {
  const h = mount()
  await h.subscribe()
  await h.send({ method: 'autostart', enabled: true })
  await h.post({ op: 'setTray', enabled: true })
  await h.post({ op: 'openFolder' })
  expect(h.replies.slice(1).map(r => r.error.code)).toEqual(['unsupported', 'unsupported', 'unsupported'])
  const send = { op: 'send', sendId: 1, peerId: 'peer', fileIds: ['item'] }
  const answer = { op: 'answer', offerId: 'offer', accept: false }
  await h.post(send)
  await h.post(answer)
  expect(h.calls).toEqual([{ op: 'request', action: send }, { op: 'request', action: answer }])
})

test('retains native errors without opening a destination for an expired inbox item', async () => {
  const h = mount()
  await h.subscribe()
  h.nativeError = { code: 'forbidden', message: 'expired' }
  await h.post({ op: 'export', id: 'expired' })
  expect(h.calls).toEqual([{ op: 'exportName', id: 'expired' }])
  expect(h.saves).toEqual([])
  expect(h.replies.at(-1)).toEqual({ id: 2, error: h.nativeError })
})

test('drops queued commands that crossed a background/resume transition', async () => {
  const h = mount()
  await h.subscribe()
  const pending = h.post({ op: 'setSharing', enabled: true })
  h.session.visibility(false)
  h.session.visibility(true)
  await pending
  expect(h.calls).toEqual([])
  expect(h.replies[1].error.code).toBe('inactive')
  await h.post({ op: 'setSharing', enabled: true })
  expect(h.calls).toEqual([{ op: 'request', action: { op: 'setSharing', enabled: true } }])
})

test('keeps grants alive through import and allows unrelated commands meanwhile', async () => {
  const h = mount()
  await h.subscribe()
  h.uris = ['picked']
  let release
  h.respond = request => request.op === 'import' ? new Promise(resolve => { release = resolve }) : 'ok'
  await h.post({ op: 'pick' })
  await h.post({ op: 'cancel', sendId: 1 })
  await h.post({ op: 'pick' })
  expect(h.replies.at(-1).error.code).toBe('busy')
  expect(h.opened).toEqual([['picked', 'r']])
  expect(h.calls).toEqual([{ op: 'import', files: [{ fd: 11, name: 'file.txt' }] },
    { op: 'request', action: { op: 'cancel', sendId: 1 } }])
  expect(h.closed).toEqual([])
  release('ok')
  await tick()
  expect(h.closed).toEqual([11])
  expect(h.replies.map(r => r.id)).toEqual([1, 3, 4, 2])
})

test('closes partial selections and suppresses provider details', async () => {
  const h = mount()
  await h.subscribe()
  h.uris = ['picked', 'private://revoked']
  await h.post({ op: 'pick' })
  expect(h.closed).toEqual([11])
  expect(h.calls).toEqual([])
  expect(h.replies[1].error.code).toBe('operationFailed')
  expect(h.replies[1].error.message).not.toContain('private://revoked')
})

test('uses only the picker destination and restores the snapshot on cancellation', async () => {
  const h = mount()
  await h.subscribe()
  await h.post({ op: 'pick' })
  expect(h.calls).toEqual([{ op: 'request', action: { op: 'snapshot' } }])
  h.uris = ['destination']
  await h.post({ op: 'export', id: 'item' })
  expect(h.saves).toEqual([['received.txt']])
  expect(h.opened).toEqual([['destination', 'w']])
  expect(h.calls.slice(1)).toEqual([{ op: 'exportName', id: 'item' }, { op: 'export', id: 'item', fd: 11 }])
  expect(h.closed).toEqual([11])
})

test('releases a prepared export on cancellation, provider error and page replacement', async () => {
  const h = mount()
  await h.subscribe()
  const action = { op: 'export', id: 'item' }
  const calls = [{ op: 'exportName', id: 'item' }, { op: 'cancelExport', id: 'item' }]
  await h.post(action)
  expect(h.replies.at(-1)).toEqual({ id: 2, data: 'snapshot' })
  h.uris = ['private://revoked']
  await h.post(action)
  expect(h.replies.at(-1).error.code).toBe('operationFailed')
  h.save = async () => { h.session.visibility(false); return ['destination'] }
  await h.post(action)
  h.bridge.navigate(h.url)
  h.session.visibility(true)
  await tick()
  expect(h.calls).toEqual([...calls, ...calls, ...calls])
  expect(h.opened).toEqual([])
  expect(h.replies.map(r => r.id)).toEqual([1, 2, 3])
})

test('waits for picker resume and discards grants from a replaced page', async () => {
  const h = mount()
  await h.subscribe()
  h.select = async () => { h.session.visibility(false); return ['picked'] }
  await h.post({ op: 'pick' })
  expect(h.opened).toEqual([])
  h.session.visibility(true)
  await tick()
  expect(h.closed).toEqual([11])
  await h.post({ op: 'pick' })
  h.bridge.navigate(h.url)
  h.session.visibility(true)
  await tick()
  expect(h.opened).toHaveLength(1)
  expect(h.replies.map(r => r.id)).toEqual([1, 2])
  expect(h.notify).toBeUndefined()
})

test('delivers untrusted names as data and releases the callback on teardown', async () => {
  const h = mount()
  await h.subscribe()
  const event = { type: 'notice', data: '"); window.bad(); //\n\u2028\u2029\\' }
  h.events.push(event)
  h.notify()
  await tick()
  expect(h.replies[1]).toEqual(event)
  h.session.close()
  expect(h.notify).toBeUndefined()
})

test('can handshake again through the real page bridge after a failed foreground subscription', async () => {
  const h = mount()
  const { port, snapshot } = connectPage(h)
  const events = []
  let disconnected
  const stop = await port.subscribe(event => events.push(event), reason => { disconnected = reason })
  h.session.visibility(false)
  h.failSubscribe = true
  h.session.visibility(true)
  await tick()
  expect(h.replies.at(-1)).toEqual({ type: 'error', data: { code: 'unavailable', message: expect.any(String) } })
  expect(disconnected).toBe(h.replies.at(-1).data.message)
  expect(h.notify).toBeUndefined()
  h.failSubscribe = false
  const retry = await port.subscribe(event => events.push(event))
  stop() // A cleanup from the old attempt must not drop the new one.
  expect(h.subscriptions).toBe(2)
  await expect(port.request({ op: 'snapshot' })).resolves.toEqual(snapshot)
  const event = { type: 'state', data: snapshot }
  h.events.push(event)
  h.notify()
  await tick()
  expect(events).toEqual([event])
  expect(h.calls).toEqual([{ op: 'request', action: { op: 'snapshot' } }])
  retry()
  h.bridge.detach()
})

test('reports a lost foreground subscription once the original URL can be verified again', async () => {
  const h = mount()
  const { port, snapshot } = connectPage(h)
  const lost = []
  const stop = await port.subscribe(() => {}, reason => lost.push(reason))
  h.session.visibility(false)
  h.urlUnavailable = true
  h.session.visibility(true)
  expect(h.notify).toBeUndefined()
  expect(lost).toEqual([])
  h.urlUnavailable = false
  await tick()
  expect(lost).toHaveLength(1)
  const retry = await port.subscribe(() => {})
  stop()
  expect(h.subscriptions).toBe(2)
  await expect(port.request({ op: 'snapshot' })).resolves.toEqual(snapshot)
  retry()
  h.bridge.detach()
})

test('releases a send when the background rejection could not reach the page, without replay', async () => {
  const h = mount()
  const { port, snapshot } = connectPage(h)
  const lost = []
  const stop = await port.subscribe(() => {}, reason => lost.push(reason))
  const send = { op: 'send', sendId: 1, peerId: 'peer', fileIds: ['file'] }
  const pending = port.request(send).catch(error => error.code)
  h.session.visibility(false)
  h.rejectDelivery = true
  await tick()
  expect(h.calls).toEqual([])
  expect(lost).toEqual([])
  h.rejectDelivery = false
  h.session.visibility(true)
  await tick()
  expect(lost).toHaveLength(1)
  expect(await pending).toBe('unavailable')
  const retry = await port.subscribe(() => {})
  stop()
  await expect(port.request({ op: 'snapshot' })).resolves.toEqual(snapshot)
  expect(h.calls).toEqual([{ op: 'request', action: { op: 'snapshot' } }])
  await expect(port.request(send)).resolves.toEqual(snapshot)
  expect(h.calls.filter(call => call.action.op === 'send')).toHaveLength(1)
  retry()
  h.bridge.detach()
})

test('a missed native wake is rearmed by a fresh subscription without draining an unverified page', async () => {
  const h = mount()
  await h.subscribe()
  h.events.push({ type: 'notice', data: 'queued' })
  h.urlUnavailable = true
  h.notify()
  h.urlUnavailable = false
  await tick()
  expect(h.drains).toBe(0)
  expect(h.notify).toBeUndefined()
  expect(h.replies.at(-1).data.code).toBe('unavailable')
  await h.subscribe()
  expect(h.drains).toBe(1)
  expect(h.replies).toContainEqual({ type: 'notice', data: 'queued' })
  h.bridge.detach()
})

test('drops a deferred disconnect when the webview has navigated, even back to the same URL', async () => {
  const h = mount()
  await h.subscribe()
  h.session.visibility(false)
  h.urlUnavailable = true
  h.session.visibility(true)
  h.bridge.navigate(h.url)
  h.urlUnavailable = false
  await h.subscribe()
  expect(h.replies).toEqual([{ id: 1, data: true }, { id: 2, data: true }])
  expect(h.subscriptions).toBe(2)
  h.bridge.detach()
})

test('recovers after repeated delivery failures without repeating consent or consuming a stale picker grant', async () => {
  const h = mount()
  await h.subscribe()
  let finish
  h.select = () => new Promise(resolve => { finish = resolve })
  await h.post({ op: 'pick' })
  const answer = { op: 'answer', offerId: 'offer', accept: true }
  h.rejectDelivery = true
  await h.post(answer)
  expect(h.notify).toBeUndefined()
  h.rejectDelivery = false
  await h.post({ op: 'setSharing', enabled: true })
  expect(h.replies.at(-1).data.code).toBe('unavailable')
  await h.subscribe()
  await h.post({ op: 'pick' })
  expect(h.replies.at(-1).error.code).toBe('busy')
  finish(['picked'])
  await tick()
  expect(h.calls).toEqual([{ op: 'request', action: answer }])
  expect(h.opened).toEqual([])
  expect(h.replies.map(reply => reply.id)).toEqual([1, undefined, 5, 6])
  expect(h.notify).toBeTypeOf('function')
  h.bridge.detach()
})

test('does not acknowledge a background or stale handshake before native subscription', async () => {
  const h = mount()
  const pending = h.subscribe()
  h.session.visibility(false)
  await pending
  await h.subscribe()
  expect(h.replies.map(reply => reply.error?.code)).toEqual(['inactive', 'inactive'])
  h.session.visibility(true)
  expect(h.subscriptions).toBe(0)
  await h.subscribe()
  expect(h.subscriptions).toBe(1)
  expect(h.replies.at(-1).data).toBe(true)
  h.bridge.detach()
})

test('idle pages never drain, and a late callback cannot consume another foreground session', async () => {
  const h = mount()
  await h.subscribe()
  const old = h.notify
  await h.subscribe()
  expect(h.subscriptions).toBe(1)
  expect(h.drains).toBe(0)
  h.session.visibility(false)
  h.events.push({ type: 'notice', data: 'resume' })
  old()
  expect(h.drains).toBe(0)
  h.session.visibility(true)
  await tick()
  expect(h.replies.at(-1)).toEqual({ type: 'notice', data: 'resume' })
  expect(h.drains).toBe(1)
  old()
  const current = h.notify
  h.bridge.navigate(h.url)
  current()
  expect(h.notify).toBeUndefined()
  expect(h.drains).toBe(1)
  await h.subscribe()
  const last = h.notify
  h.bridge.detach()
  last()
  expect(h.drains).toBe(1)
})

test('a wake during a slow delivery is coalesced and drained after the current batch', async () => {
  const h = mount()
  await h.subscribe()
  let unblock
  h.holdDelivery = new Promise(resolve => { unblock = resolve })
  h.events.push({ type: 'notice', data: 'first' })
  h.notify()
  h.events.push({ type: 'notice', data: 'second' })
  h.notify()
  h.notify()
  expect(h.drains).toBe(1)
  unblock()
  await tick()
  expect(h.drains).toBe(2)
  expect(h.replies.slice(1).map(x => x.data)).toEqual(['first', 'second'])
})

test('suspending a page stops the remainder of an in-flight batch', async () => {
  const h = mount()
  await h.subscribe()
  let unblock
  h.holdDelivery = new Promise(resolve => { unblock = resolve })
  h.events.push({ type: 'notice', data: 'first' }, { type: 'notice', data: 'stale' })
  h.notify()
  h.session.visibility(false)
  h.session.visibility(true)
  unblock()
  await tick()
  expect(h.replies.slice(1).map(x => x.data)).toEqual(['first'])
})

test('a rejected web delivery does not strand the next native wakeup', async () => {
  const h = mount()
  await h.subscribe()
  let fail
  h.holdDelivery = new Promise((_, reject) => { fail = reject })
  h.events.push({ type: 'notice', data: 'first' })
  h.notify()
  h.holdDelivery = undefined
  h.events.push({ type: 'notice', data: 'second' })
  h.notify()
  fail(new Error('interrupted'))
  await tick()
  expect(h.drains).toBe(2)
  expect(h.replies.at(-1).data).toBe('second')
})
