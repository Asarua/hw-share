import type { Action, Offer, Peer, ShareFile } from '../generated/contracts'

// Keep native action names and payload construction out of the views.
export function createCommands(run: (action: Action, notice?: string) => Promise<void>) {
  return {
    setSharing: (enabled: boolean) => run({ op: 'setSharing', enabled }),
    refreshPeers: () => run({ op: 'peers' }),
    scan: () => run({ op: 'scan' }),
    pickFiles: () => run({ op: 'pick' }),
    removeFile: (id: string) => run({ op: 'remove', id }),
    clearFiles: () => run({ op: 'clearFiles' }),
    send: (sendId: number, peer: Peer, files: ShareFile[]) =>
      run({ op: 'send', sendId, peerId: peer.id, fileIds: files.map(file => file.id) }),
    cancel: (sendId: number) => run({ op: 'cancel', sendId }),
    answer: (offer: Offer, accept: boolean) =>
      run({ op: 'answer', offerId: offer.offerId, accept: accept && Date.now() < offer.expiresAt }),
    setTray: (enabled: boolean) => run({ op: 'setTray', enabled }),
    saveName: (name: string) => run({ op: 'saveName', name }, '设备名称已保存'),
    chooseFolder: () => run({ op: 'chooseFolder' }),
    openFolder: () => run({ op: 'openFolder' }),
    exportFile: (id: string) => run({ op: 'export', id }),
    clearHistory: () => run({ op: 'clearHistory' }),
  }
}

export type Commands = ReturnType<typeof createCommands>
