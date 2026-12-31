import type { Change, Client, Snapshot } from '../generated/contracts'

export interface WindowControls {
  isMaximized(): Promise<boolean>
  minimize(): Promise<void>
  toggleMaximize(): Promise<void>
  close(): Promise<void>
}

export interface SharePort extends Pick<Client, 'request'>, Partial<Pick<Client, 'autostart' | 'listInbox'>> {
  initial: Pick<Snapshot, 'platform' | 'mobile'>
  controls?(): WindowControls
  subscribe(receive: (value: Change) => void, onDisconnect?: (message: string) => void): Promise<() => void>
}

// A native feature needs both a registered host capability and the matching bridge.
export function nativeServices(bridge: SharePort, capabilities: Snapshot['capabilities']) {
  return {
    controls: capabilities.windowControls ? bridge.controls?.() : undefined,
    autostart: capabilities.autostart ? bridge.autostart : undefined,
    listInbox: capabilities.inbox ? bridge.listInbox : undefined,
  }
}

// The custom title bar must still work if the transfer session cannot start.
// Only frameless hosts grant access to this read-only window command.
export async function probeWindowControls(port: SharePort) {
  try {
    const controls = port.controls?.()
    await controls?.isMaximized()
    return controls
  } catch {
    return undefined
  }
}
