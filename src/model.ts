export type Peer = {
  id: string; name: string; host: string; port: number
  kind: 'phone' | 'tablet' | 'computer' | 'unknown'
}
export type ShareFile = { id: string; name: string; size: number }
export type Offer = { offerId: string; name: string; host: string; count: number; bytes: number; expiresAt: number }
export type Progress = { direction: 'recv' | 'send'; name: string; file: string; bytes: number; total: number; speed: number }
export type RecordItem = {
  id: string; direction: 'send' | 'recv'; name: string; count: number; bytes: number
  at: number; ok: boolean; error?: string
}
export type Snapshot = {
  platform: 'windows' | 'macos' | 'linux' | 'android' | 'ios' | 'web'
  mobile: boolean; available: boolean; traySupported: boolean; tray: boolean
  name: string; saveDir: string; running: boolean; busy: boolean; sending: boolean
  peers: Peer[]; files: ShareFile[]; offer: Offer | null; progress: Progress | null
  history: RecordItem[]; revision: number
}
export type Action =
  | { op: 'snapshot' | 'toggle' | 'scan' | 'peers' | 'pick' | 'clearFiles' | 'cancel' | 'chooseFolder' | 'openFolder' | 'clearHistory' }
  | { op: 'remove' | 'export'; id: string }
  | { op: 'send'; peerId: string; fileIds: string[] }
  | { op: 'answer'; offerId: string; accept: boolean }
  | { op: 'setTray'; enabled: boolean }
  | { op: 'saveName'; name: string }

export function retainedPeer(previous: Peer | null, list: Peer[]): Peer | null {
  if (!previous) return null
  const matches = list.filter(p => p.id === previous.id)
  const p = matches[0]
  return matches.length === 1 && p.name === previous.name && p.host === previous.host &&
    p.port === previous.port && p.kind === previous.kind ? p : null
}

export function maySend(s: Snapshot, selected: Peer | null): selected is Peer {
  return s.available && s.running && !s.busy && !s.sending && s.files.length > 0 &&
    !s.offer && !!retainedPeer(selected, s.peers)
}

export function snapshotAfter(current: Snapshot, next: Snapshot): Snapshot {
  return next.revision >= current.revision ? next : current
}
