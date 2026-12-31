import { useEffect, useRef, useState } from 'react'
import type { Peer, Snapshot } from '../../generated/contracts'
import type { Commands } from '../../session/commands'
import type { FileDialog } from '../../session/useSession'
import { selectionFor } from './selection'

export type Sharing = ReturnType<typeof useSharing>

// Stay mounted while switching pages. Only the user's explicit selection can be sent to.
export function useSharing(state: Snapshot, commands: Commands, fileDialog?: FileDialog) {
  const [scanning, setScanning] = useState(false)
  const [submitting, setSubmitting] = useState<{ sendId: number; recipient: string } | null>(null)
  const [choice, select] = useState<Peer | null>(null)
  const { selected, recipient } = selectionFor(state, choice)
  const scanTimer = useRef<number | undefined>(undefined)
  const canScan = state.actions.canScan && !scanning

  useEffect(() => {
    if (!state.running) return
    void commands.refreshPeers()
    const timer = window.setInterval(commands.refreshPeers, 2200)
    return () => window.clearInterval(timer)
  }, [state.running, commands])

  useEffect(() => () => window.clearTimeout(scanTimer.current), [])

  useEffect(() => {
    if (choice && !selected) select(null)
  }, [choice, selected])

  function scan() {
    if (!canScan) return
    select(null)
    setScanning(true)
    void commands.scan()
    window.clearTimeout(scanTimer.current)
    scanTimer.current = window.setTimeout(() => {
      setScanning(false)
      void commands.refreshPeers()
    }, 1700)
  }

  function toggleService() {
    if (state.actions.locked) return
    select(null)
    void commands.setSharing(!state.running)
  }

  // The host advances sendId when a transfer ends, even if its reply is still in flight.
  const active = submitting?.sendId === state.sendId ? submitting : null
  const addingFiles = fileDialog?.op === 'pick' || state.pendingImports > 0
  const canPick = !fileDialog && !addingFiles && !state.actions.locked
  const canSend = !!recipient && !active && !addingFiles
  const sendingTo = state.sendProgress?.name || active?.recipient
  async function send() {
    if (!recipient || !canSend) return
    const { sendId, files } = state
    setSubmitting({ sendId, recipient: recipient.name || recipient.host })
    select(null)
    try {
      await commands.send(sendId, recipient, files)
    } finally {
      setSubmitting(current => current?.sendId === sendId ? null : current)
    }
  }

  return {
    selected, select, scanning: state.running && scanning, canScan, scan,
    addingFiles, canPick, canSend, send, sendingTo, toggleService,
  }
}
