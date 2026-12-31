import { useEffect, useState } from 'react'
import { Download, Inbox, LoaderCircle, RefreshCw } from 'lucide-react'
import type { ShareFile } from '../../generated/contracts'
import type { SharePort } from '../../platform/port'
import type { FileDialog } from '../../session/useSession'
import { FileSummary } from '../../shared/FileSummary'

type InboxProps = {
  list: NonNullable<SharePort['listInbox']>
  exportFile: (id: string) => Promise<void>
  fileDialog?: FileDialog
  lastReceipt?: string
}

export function MobileInbox({ list, exportFile, fileDialog, lastReceipt }: InboxProps) {
  const [files, setFiles] = useState<ShareFile[]>([])
  const [refresh, setRefresh] = useState(0)
  const [loading, setLoading] = useState(true)
  const [failure, setFailure] = useState('')
  const saving = fileDialog?.op === 'export' ? fileDialog.id : undefined
  useEffect(() => {
    let stale = false
    setLoading(true)
    setFailure('')
    void list()
      .then(items => { if (!stale) setFiles(items) })
      .catch(err => { if (!stale) setFailure(err instanceof Error ? err.message : String(err)) })
      .finally(() => { if (!stale) setLoading(false) })
    return () => { stale = true }
  }, [list, refresh, lastReceipt])

  return <section className="pref inbox" aria-label="收件箱" aria-busy={loading}>
    <div className="panel-head">
      <h2><Inbox />收件箱{!failure && !loading && <span className="count">{files.length}</span>}</h2>
      <button className="link" onClick={() => setRefresh(n => n + 1)} disabled={loading || !!fileDialog}>
        <RefreshCw className={loading ? 'spin' : ''} />刷新
      </button>
    </div>
    {failure ? <p role="alert" className="danger">{failure}</p>
      : loading ? <p role="status">正在读取文件…</p>
      : files.length === 0 ? <p>收到的文件会保存在这里。</p>
      : <>
        {saving ? <p role="status">正在另存文件…</p> : <p>选择「另存为」，将文件复制到其他位置。</p>}
        <ul className="inbox-files">
          {files.map(file => <li className="file-row" key={file.id}>
            <FileSummary file={file} />
            <button className="link" aria-label={'另存为 ' + file.name} disabled={!!fileDialog}
              onClick={() => exportFile(file.id)}>
              {saving === file.id ? <LoaderCircle className="spin" /> : <Download />}另存为
            </button>
          </li>)}
        </ul>
      </>}
  </section>
}
