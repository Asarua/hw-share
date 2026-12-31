import { useEffect, useRef, useState } from 'react'
import { AlertCircle, CheckCircle2, CircleX, Upload, X } from 'lucide-react'
import { SettingsPage } from '../features/settings/SettingsPage'
import { SharePage } from '../features/share/SharePage'
import { useSharing } from '../features/share/useSharing'
import { Activity } from '../features/transfers/Activity'
import { HistoryPage } from '../features/transfers/HistoryPage'
import { OfferDialog } from '../features/transfers/OfferDialog'
import type { SharePort } from '../platform/port'
import { useSession } from '../session/useSession'
import { Shell, type Page } from './Shell'

export default function App({ port, productName }: { port: SharePort; productName: string }) {
  const { state, commands, services, fileDialog, dragging, feedback, connection } = useSession(port, productName)
  const sharing = useSharing(state, commands, fileDialog)
  const [page, setPage] = useState<Page>('share')
  const { error, notice, dismiss } = feedback
  const { offer } = state

  // Explorer and the tray can deliver a new file while another page is open.
  // A re-selection has a fresh grant ID. Deletions and progress must not navigate.
  const previousFiles = useRef(state.files)
  useEffect(() => {
    if (state.mobile || !connection.connected) return
    const previous = previousFiles.current
    previousFiles.current = state.files
    if (dragging || state.files.length > previous.length) {
      setPage('share')
    } else if (page !== 'share' && previous !== state.files) {
      const known = new Set(previous.map(file => file.id))
      if (state.files.some(file => !known.has(file.id))) setPage('share')
    }
  }, [connection.connected, dragging, page, state.files, state.mobile])

  const overlays = (
    <>
      {offer && <OfferDialog key={offer.offerId} offer={offer} controls={services.controls}
        answer={accept => commands.answer(offer, accept)} />}
      {dragging && !state.sending && !offer && <div className="drop-cover">
        <div><Upload size={30} /><strong>松开以添加文件</strong></div>
      </div>}
      {state.available && (error || notice) &&
        <div role={error ? 'alert' : 'status'} className={error ? 'toast failed' : 'toast'}>
          {error ? <CircleX/> : <CheckCircle2/>}
          <span>{error || notice}</span>
          <button className="icon-btn" aria-label="关闭提示" onClick={dismiss}><X /></button>
        </div>}
    </>
  )

  return (
    <Shell productName={productName} page={page} navigate={setPage} state={state}
      toggleService={sharing.toggleService} controls={services.controls} overlays={overlays}>
      {connection.failure ? (
        <div role="alert" className="unavailable">
          <AlertCircle />
          <span>{connection.failure}</span>
          <button className="link" onClick={connection.retry}>重试连接</button>
        </div>
      ) : !state.available && (state.revision >= 0 || error) &&
        <div role="status" className="unavailable">
          <AlertCircle/>
          {error || '暂时无法启动局域网共享，请检查网络连接和应用权限。'}
        </div>}
      {state.sending && <Activity progress={state.sendProgress} cancel={() => commands.cancel(state.sendId)} />}
      {state.receiveProgress && <Activity progress={state.receiveProgress} />}
      {page === 'share' && <SharePage state={state} sharing={sharing} commands={commands}
        edit={() => setPage('settings')} />}
      {page === 'history' && <HistoryPage history={state.history} clearHistory={commands.clearHistory} />}
      {page === 'settings' && <SettingsPage state={state} commands={commands} services={services} fileDialog={fileDialog} />}
    </Shell>
  )
}
