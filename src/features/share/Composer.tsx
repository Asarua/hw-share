import { ChevronRight, Files, LoaderCircle, Plus, Send, Trash2, X } from 'lucide-react'
import type { Snapshot } from '../../generated/contracts'
import type { Commands } from '../../session/commands'
import { FileSummary } from '../../shared/FileSummary'
import { formatSize } from '../../shared/format'
import { sendStatus } from '../transfers/status'
import { FolderArt } from './artwork/Illustrations'
import { SafetyNote } from './SafetyNote'
import type { Sharing } from './useSharing'

type ComposerProps = {
  state: Pick<Snapshot, 'files' | 'actions' | 'mobile' | 'capabilities' | 'sending' | 'sendProgress'>
  commands: Pick<Commands, 'pickFiles' | 'clearFiles' | 'removeFile'>
  sharing: Pick<Sharing, 'addingFiles' | 'canPick' | 'canSend' | 'send' | 'selected' | 'sendingTo'>
}

export function Composer({ state, commands, sharing }: ComposerProps) {
  const total = state.files.reduce((sum, file) => sum + file.size, 0)
  const count = state.files.length
  const locked = state.actions.locked || sharing.addingFiles
  return (
    <section className="panel composer">
      <div className="panel-head">
        <h2><Files />待发文件{count > 0 && <span className="count">{count}</span>}</h2>
        {count > 0 && <div className="actions">
          <button className="link" onClick={commands.pickFiles} disabled={!sharing.canPick}><Plus />添加</button>
          <button className="icon-btn" onClick={commands.clearFiles} disabled={locked}
            aria-label="清空待发文件" title="清空待发文件"><Trash2 /></button>
        </div>}
      </div>

      {count === 0
        ? <button className="drop-zone" onClick={commands.pickFiles} disabled={!sharing.canPick}>
            <FolderArt />
            {!state.mobile && state.capabilities.dragDrop ? <span className="drop-copy">
              <strong>拖放文件到这里</strong>
              <span className="pick-label"><Plus />选择文件</span>
            </span> : <span className="drop-copy">
              <strong>选择文件</strong>
              <small>{state.capabilities.dragDrop ? '也可以将文件拖到这里' : '从本机添加要发送的文件'}</small>
            </span>}
            <ChevronRight className="compact-only" />
          </button>
        : <div className="scroll-list files">
            {state.files.map(file => <div key={file.id} className="file-row">
              <FileSummary file={file} tooltip />
              <button className="icon-btn" aria-label={`移除 ${file.name}`} disabled={locked}
                onClick={() => commands.removeFile(file.id)}><X /></button>
            </div>)}
          </div>}
      <div className="send-bar">
        <div className="recipient">
          <span>发送至</span>
          {state.sending
            ? <strong dir="auto">{sharing.sendingTo || '设备名称未知'}</strong>
            : sharing.selected
            ? <strong title={sharing.selected.host} dir="auto">{sharing.selected.name || sharing.selected.host}</strong>
            : <span>尚未选择设备</span>}
        </div>
        <button className="btn primary send" disabled={!sharing.canSend}
          onClick={sharing.send}>
          {sharing.addingFiles && !state.sending
            ? <><LoaderCircle className="spin" /><span role="status">正在添加文件…</span></>
            : <><Send />{state.sending ? sendStatus(state.sendProgress) : '发送文件'}
              {count > 0 && <span>· {formatSize(total)}</span>}</>}
        </button>
        {!state.mobile && <SafetyNote />}
      </div>
    </section>
  )
}
