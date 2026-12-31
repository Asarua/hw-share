import { useState } from 'react'
import { ArrowDownLeft, ArrowUpRight, History, Inbox, Trash2 } from 'lucide-react'
import type { RecordItem } from '../../generated/contracts'
import { formatSize } from '../../shared/format'

export function HistoryPage({ history, clearHistory }: { history: RecordItem[]; clearHistory: () => void }) {
  const [confirm, setConfirm] = useState(false)
  return (
    <section className="panel records">
      <div className="panel-head">
        <h2><History />本次会话</h2>
        {history.length > 0 && (confirm
          ? <div className="actions">
              <button className="link" onClick={() => setConfirm(false)}>取消</button>
              <button className="link danger" onClick={() => { clearHistory(); setConfirm(false) }}>确认清空</button>
            </div>
          : <button className="link muted" onClick={() => setConfirm(true)}><Trash2 />清空记录</button>)}
      </div>
      {history.length === 0
        ? <div className="empty">
            <span className="history-icon"><Inbox size={35}/></span>
            <h3>暂无传输记录</h3><p>发送或接收文件后，记录会显示在这里。</p>
          </div>
        : <ul>
            {history.map(entry => {
              const sending = entry.direction === 'send'
              const date = new Date(entry.at)
              return <li key={entry.id}>
                <span className={`file-icon ${sending ? 'blue' : 'mint'}`}>{sending ? <ArrowUpRight/> : <ArrowDownLeft/>}</span>
                <div className="lines">
                  <strong>{sending ? '发送至' : '接收自'} <bdi>{entry.name}</bdi></strong>
                  <small>{!sending && !entry.ok && '已保存 '}{entry.count} 个文件 · {formatSize(entry.bytes)}</small>
                  {entry.error && <span className="error-detail">{entry.error}</span>}
                </div>
                <div className="result">
                  <span className={entry.ok ? 'success' : 'danger'}>{entry.ok ? '已完成' : '未完成'}</span>
                  <time dateTime={date.toISOString()}>{date.toLocaleTimeString('zh-CN', { hour12: false })}</time>
                </div>
              </li>
            })}
          </ul>}
    </section>
  )
}
