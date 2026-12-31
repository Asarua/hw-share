import { useEffect, useReducer, useState } from 'react'
import type { Change } from '../generated/contracts'
import { probeWindowControls, type SharePort, type WindowControls } from '../platform/port'

// Subscribe before reading the snapshot. A newer event can also finish initialization
// if the first snapshot request failed. Retrying never repeats a user action.
export function useConnection(port: SharePort, receive: (event: Change) => void) {
  const [attempt, retry] = useReducer(value => value + 1, 0)
  const [failure, setFailure] = useState('')
  const [connected, setConnected] = useState(false)
  const [fallbackControls, setFallbackControls] = useState<WindowControls>()

  useEffect(() => {
    let disposed = false
    let ready = false
    let unsubscribe: (() => void) | undefined
    setFailure('')
    setConnected(false)

    function disconnect(message: string) {
      if (disposed) return
      disposed = true
      unsubscribe?.()
      setConnected(false)
      setFailure(message || '本地服务连接已中断。')
    }

    function onChange(event: Change) {
      if (disposed) return
      if (event.type === 'state' && !ready) {
        ready = true
        if (unsubscribe) setConnected(true)
        setFailure('')
        setFallbackControls(undefined)
      }
      receive(event)
    }

    async function connect() {
      try {
        const stop = await port.subscribe(onChange, disconnect)
        if (disposed) return stop()
        unsubscribe = stop
        if (ready) setConnected(true)
        const data = await port.request({ op: 'snapshot' })
        onChange({ type: 'state', data })
      } catch (error) {
        if (disposed || (unsubscribe && ready)) return
        setFailure((unsubscribe && error instanceof Error && error.message) || '无法连接本地传输服务。')
        const controls = await probeWindowControls(port)
        if (!disposed && !ready) setFallbackControls(controls)
      }
    }

    void connect()
    return () => {
      if (disposed) return
      disposed = true
      unsubscribe?.()
    }
  }, [port, receive, attempt])

  return { connected, failure, retry, fallbackControls }
}
