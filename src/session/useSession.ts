import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import type { Action, Change, Snapshot } from '../generated/contracts'
import { nativeServices, type SharePort } from '../platform/port'
import { useConnection } from './useConnection'
import { createCommands } from './commands'
import { initialSnapshot, snapshotAfter } from './snapshot'

export type Session = ReturnType<typeof useSession>
export type FileDialog = Extract<Action, { op: 'pick' | 'export' }>

export function useSession(port: SharePort, productName: string) {
  const offline = useMemo(() => initialSnapshot(port.initial, productName), [port, productName])
  const [latest, setState] = useState(offline)
  const observed = useRef(offline)
  const [error, setError] = useState('')
  const [notice, setNotice] = useState('')
  const [dragging, setDragging] = useState(false)
  const [fileDialog, setFileDialog] = useState<FileDialog>()
  const pending = useRef(new Map<string, { intent?: number | boolean | string; task: Promise<void> }>())

  const apply = useCallback((next: Snapshot) => {
    if (snapshotAfter(observed.current, next) !== next) return
    observed.current = next
    // A tray action may undo a confirmed setting before its IPC reply arrives.
    // Retire the old intent even if React batches both events into one render.
    if (pending.current.get('setSharing')?.intent === next.running) pending.current.delete('setSharing')
    if (pending.current.get('setTray')?.intent === next.tray) pending.current.delete('setTray')
    setState(next)
  }, [])

  const receive = useCallback((event: Change) => {
    if (event.type === 'state') apply(event.data)
    else if (event.type === 'drag') setDragging(event.data)
    else if (event.type === 'error') setError(event.data.message)
    else setNotice(event.data)
  }, [apply])
  const connection = useConnection(port, receive)
  // Keep the revision guard across reconnects, but revoke the old session's UI immediately.
  const state = connection.connected ? latest : offline
  useEffect(() => {
    if (!connection.connected) {
      pending.current.clear()
      setFileDialog(undefined)
      setDragging(false)
      setError('')
      setNotice('')
    }
  }, [connection.connected])
  const services = nativeServices(port, state.capabilities)
  if (state.revision < 0) services.controls = connection.fallbackControls

  const run = useCallback((action: Action, message?: string) => {
    const dialog = action.op === 'pick' || action.op === 'export' ? action : undefined
    const key = dialog ? 'fileDialog' : action.op === 'remove' ? 'remove/' + action.id
      : action.op === 'answer' ? 'answer/' + action.offerId : action.op
    // A state event can confirm a change before the command returns. Only
    // coalesce clicks that still request the same target state.
    const intent = 'enabled' in action ? action.enabled
      : action.op === 'saveName' ? action.name
      : action.op === 'export' ? action.id
      : 'sendId' in action ? action.sendId : undefined
    const active = pending.current.get(key)
    if (active && active.intent === intent) return active.task
    if (dialog && active) {
      setError('请等待当前文件操作完成。')
      return Promise.resolve()
    }
    if (dialog) setFileDialog(dialog)

    // A later send replaces its predecessor, even if the earlier IPC reply was lost.
    if (action.op === 'send') pending.current.delete('cancel')
    const current = () => pending.current.get(key)?.task === request

    async function execute(): Promise<void> {
      if (!current()) return
      if (action.op !== 'peers') {
        setError(''); setNotice('')
      }
      try {
        const snapshot = await port.request(action)
        if (!current()) return
        apply(snapshot)
        if (message) setNotice(message)
      } catch (err) {
        // Only the dialog for this offer can retry a decision. Never replay consent.
        if (action.op === 'answer') throw err
        if (current()) setError(err instanceof Error ? err.message : String(err))
      }
    }

    const request: Promise<void> = Promise.resolve().then(execute).finally(() => {
      if (!current()) return
      pending.current.delete(key)
      if (dialog) setFileDialog(undefined)
    })
    pending.current.set(key, { intent, task: request })
    return request
  }, [port, apply])
  const commands = useMemo(() => createCommands(run), [run])

  useEffect(() => {
    if (!notice) return
    const timer = window.setTimeout(() => setNotice(''), 3500)
    return () => window.clearTimeout(timer)
  }, [notice])

  return {
    state,
    commands,
    services,
    fileDialog,
    connection,
    dragging: state.capabilities.dragDrop && dragging,
    feedback: {
      error,
      notice,
      dismiss() { setError(''); setNotice('') },
    },
  }
}
