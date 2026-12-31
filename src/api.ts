import { useCallback, useEffect, useRef, useState } from 'react'
import { maySend, retainedPeer, snapshotAfter, type Action, type Peer, type Snapshot } from './model'
import { port, productName } from './port'
export type { Peer, ShareFile, Progress, Offer, RecordItem, Snapshot } from './model'

const initial: Snapshot = {
  platform: 'web', mobile: false, available: false, tray: false, traySupported: false,
  running: false, busy: false, sending: false, name: productName, saveDir: '',
  peers: [], files: [], offer: null, progress: null, history: [], revision: -1,
}

export function useShare() {
  const [state, setState] = useState(initial)
  const [error, setError] = useState('')
  const [notice, setNotice] = useState('')
  const [dragging, setDragging] = useState(false)
  const [scanning, setScanning] = useState(false)
  const [choice, select] = useState<Peer | null>(null)
  const selected = retainedPeer(choice, state.peers)
  const pending = useRef(new Set<string>())
  const scanTimer = useRef<number | undefined>(undefined)
  const apply = useCallback((next: Snapshot) => {
    setState(current => snapshotAfter(current, next))
  }, [])
  const run = useCallback(async (action: Action, message?: string) => {
    if (pending.current.has(action.op)) return
    pending.current.add(action.op)
    try {
      if (action.op !== 'peers' && action.op !== 'snapshot') {
        setError(''); setNotice('')
      }
      apply(await port.request(action))
      if (message) setNotice(message)
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err))
    } finally {
      pending.current.delete(action.op)
    }
  }, [apply])
  useEffect(() => {
    let disposed = false
    const stop = port.subscribe(event => {
      if (disposed) return
      if (event.type === 'state') apply(event.data)
      else if (event.type === 'drag') setDragging(event.data)
      else if (event.type === 'error') setError(event.data)
      else setNotice(event.data)
    })
    void stop.then(() => { if (!disposed) void run({ op: 'snapshot' }) })
      .catch(() => setError('无法连接本地传输服务。'))
    return () => {
      disposed = true
      void stop.then(off => off()).catch(() => {})
      window.clearTimeout(scanTimer.current)
    }
  }, [apply, run])
  useEffect(() => {
    if (!state.running) return
    void run({ op: 'peers' })
    const timer = window.setInterval(() => void run({ op: 'peers' }), 2200)
    return () => window.clearInterval(timer)
  }, [state.running, run])
  useEffect(() => {
    if (choice && !selected) select(null)
  }, [choice, selected])
  useEffect(() => {
    if (!notice) return
    const timer = window.setTimeout(() => setNotice(''), 3500)
    return () => window.clearTimeout(timer)
  }, [notice])
  const scan = () => {
    if (!state.running || state.busy || state.sending || scanning) return
    select(null); setScanning(true)
    void run({ op: 'scan' })
    window.clearTimeout(scanTimer.current)
    scanTimer.current = window.setTimeout(() => {
      setScanning(false)
      void run({ op: 'peers' })
    }, 1700)
  }
  return {
    ...state, productName, error, notice, dragging, selected, select, scanning: state.running && scanning,
    toggleService() { select(null); void run({ op: 'toggle' }) },
    scan,
    pickFiles() { void run({ op: 'pick' }) },
    removeFile(id: string) { void run({ op: 'remove', id }) },
    clearFiles() { void run({ op: 'clearFiles' }) },
    send() {
      if (!maySend(state, selected)) return
      const peerId = selected.id
      select(null)
      void run({ op: 'send', peerId, fileIds: state.files.map(f => f.id) })
    },
    cancel() { void run({ op: 'cancel' }) },
    answer(accept: boolean) {
      const o = state.offer
      if (o) void run({ op: 'answer', offerId: o.offerId, accept: accept && Date.now() < o.expiresAt })
    },
    setTray(enabled: boolean) { void run({ op: 'setTray', enabled }) },
    saveName(name: string) { void run({ op: 'saveName', name }, '设备名称已保存') },
    chooseFolder() { void run({ op: 'chooseFolder' }) },
    openFolder() { void run({ op: 'openFolder' }) },
    autostart: port.autostart,
    listInbox: port.listInbox,
    exportFile(id: string) { return run({ op: 'export', id }) },
    clearHistory() { void run({ op: 'clearHistory' }) },
    dismiss() { setError(''); setNotice('') },
  }
}
