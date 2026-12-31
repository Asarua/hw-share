import type { Snapshot } from '../generated/contracts'
import type { SharePort } from '../platform/port'

export function initialSnapshot(initial: SharePort['initial'], productName: string): Snapshot {
  return {
    actions: { locked: true, canScan: false, canSend: false, canConfigure: false },
    capabilities: { autostart: false, inbox: false, folders: false, dragDrop: false, windowControls: false },
    ...initial, available: false, tray: false, traySupported: false,
    running: false, busy: false, sending: false, sendId: 0, name: productName, saveDir: '',
    peers: [], files: [], pendingImports: 0, offer: null, sendProgress: null, receiveProgress: null, history: [], revision: -1,
  }
}

export function snapshotAfter(current: Snapshot, next: Snapshot): Snapshot {
  return next.revision >= current.revision ? next : current
}
