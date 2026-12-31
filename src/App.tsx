import { useCallback, useEffect, useRef, useState } from 'react'
import {
  AlertCircle, ArrowDownLeft, ArrowUpRight, Check, CheckCircle2,
  ChevronRight, CircleX, Download, File, FileArchive, FileAudio, FileImage, FileText,
  FileVideo, Files, FolderOpen, History, Inbox, Laptop, LoaderCircle, Monitor,
  PencilLine, Plus, Power, Radar, RefreshCw, Send, Settings2,
  Smartphone, Tablet, Trash2, Upload, X,
} from 'lucide-react'
import { useShare, type Peer, type ShareFile } from './api'
import { FolderArt, NearbyArt } from './Illustrations'
import { DesktopNearby, SafetyNote, WindowButtons } from './Desktop'
import { syncAutostart, type LoginState } from './autostart'
import './app.css'
import './desktop.css'

type Share = ReturnType<typeof useShare>
type Incoming = NonNullable<Share['offer']>
const brand = new URL('../brand.svg', import.meta.url).href
const pages = [
  { id: 'share', title: '传送文件', icon: Send },
  { id: 'history', title: '传输记录', icon: History },
  { id: 'settings', title: '偏好设置', icon: Settings2 },
] as const
type Page = typeof pages[number]['id']

function size(bytes: number) {
  const units = ['B', 'KB', 'MB', 'GB', 'TB']
  if (!Number.isFinite(bytes) || bytes < 0) return '大小未知'
  const index = Math.min(units.length - 1, Math.floor(Math.log2(Math.max(1, bytes)) / 10))
  return `${Number((bytes / 1024 ** index).toFixed(1))} ${units[index]}`
}

function Switch({ label, on, disabled, toggle }: {
  label: string; on: boolean; disabled: boolean; toggle: () => void
}) {
  return <button role="switch" aria-label={label} aria-checked={on}
    className="toggle" onClick={toggle} disabled={disabled}><span /></button>
}

function Device({ peer }: { peer: Peer }) {
  const Icon = { phone: Smartphone, computer: Monitor, tablet: Tablet, unknown: Laptop }[peer.kind] ?? Laptop
  return <>
    <span className={`device-icon ${peer.kind}`}><Icon size={24} /></span>
    <span className="lines">
      <strong title={peer.name} dir="auto">{peer.name || '未命名设备'}</strong>
      <small>{peer.host}:{peer.port}</small>
    </span>
  </>
}

function DeviceChoices({ app, locked }: { app: Share; locked: boolean }) {
  return (
    <div className="scroll-list devices" role="group" aria-label="选择接收设备">
      {app.peers.map(peer => {
        const selected = peer.id === app.selected?.id
        return (
          <button key={peer.id} className="device" disabled={locked} aria-pressed={selected}
            onClick={() => app.select(selected ? null : peer)}>
            <Device peer={peer} />
            <span className="choice">{selected && <Check size={13} strokeWidth={3} />}</span>
          </button>
        )
      })}
    </div>
  )
}

function Nearby({ app, desktop, edit }: { app: Share; desktop: boolean; edit: () => void }) {
  const locked = !app.available || app.busy || app.sending
  const devices = <DeviceChoices app={app} locked={locked} />
  if (desktop) return <DesktopNearby app={app} devices={devices} edit={edit} />
  return (
    <section className={app.selected ? 'panel nearby has-choice' : 'panel nearby'}>
      <div className="panel-head">
        <h2><Radar />附近设备{app.running && <span className="count">{app.peers.length}</span>}</h2>
        {app.running && <div className="actions">
          {app.selected && <button className="link compact-only" onClick={() => app.select(null)} disabled={locked}>重选</button>}
          <button className="link" aria-label="重新搜索设备" disabled={locked || app.scanning}
            onClick={app.scan}><RefreshCw className={app.scanning ? 'spin' : ''} />{app.scanning ? '搜索中' : '刷新'}</button>
        </div>}
      </div>

      {app.running && app.peers.length > 0
        ? devices
        : <div className="discovery">
            <NearbyArt active={app.running} />
            <div className="discovery-copy">
              <h3>{app.running ? app.scanning ? '正在寻找附近设备' : '暂未发现设备' : '局域网共享已关闭'}</h3>
              <p>{app.running ? '请确认对方已开启共享，并连接了同一个局域网。' : '开启后，同一网络中的设备可以发现你。'}</p>
              {!app.running && <button className="btn primary start" disabled={locked} onClick={app.toggleService}>
                {app.busy ? <LoaderCircle className="spin" /> : <Radar />}开启共享
              </button>}
            </div>
          </div>}
      <SafetyNote />
    </section>
  )
}

function FileType({ file }: { file: ShareFile }) {
  const ext = file.name.includes('.') ? file.name.split('.').pop()?.toLowerCase() : ''
  const [Icon, color] = /^(png|jpe?g|heic|webp|gif|bmp|svg)$/.test(ext ?? '') ? [FileImage, 'mint'] as const
    : /^(zip|gz|7z|tar|rar)$/.test(ext ?? '') ? [FileArchive, 'amber'] as const
    : /^(mp3|flac|wav|aac|m4a)$/.test(ext ?? '') ? [FileAudio, 'purple'] as const
    : /^(mp4|mov|avi|webm|mkv)$/.test(ext ?? '') ? [FileVideo, 'purple'] as const
    : /^(pdf|docx?|xlsx?|txt|md|pptx?)$/.test(ext ?? '') ? [FileText, 'blue'] as const
    : [File, 'neutral'] as const
  return <span className={`file-icon ${color}`}><Icon /></span>
}

function Composer({ app, desktop }: { app: Share; desktop: boolean }) {
  const total = app.files.reduce((sum, file) => sum + file.size, 0)
  const count = app.files.length
  const locked = !app.available || app.sending || app.busy
  return (
    <section className="panel composer">
      <div className="panel-head">
        <h2><Files />待发文件{count > 0 && <span className="count">{count}</span>}</h2>
        {count > 0 && <div className="actions">
          <button className="link" onClick={app.pickFiles} disabled={locked}><Plus />添加</button>
          <button className="icon-btn" onClick={app.clearFiles} disabled={locked}
            aria-label="清空待发文件" title="清空待发文件"><Trash2 /></button>
        </div>}
      </div>

      {count === 0
        ? <button className="drop-zone" onClick={app.pickFiles} disabled={locked}>
            <FolderArt />
            {desktop ? <span className="drop-copy">
              <strong>拖放文件到这里</strong>
              <span className="pick-label"><Plus />选择文件</span>
            </span> : <span className="drop-copy">
              <strong>选择文件</strong>
              <small>{app.mobile ? '从本机添加要发送的文件' : '也可以将文件拖到这里'}</small>
            </span>}
            <ChevronRight className="compact-only" />
          </button>
        : <div className="scroll-list files">
            {app.files.map(file => <div key={file.id} className="file-row">
              <FileType file={file} />
              <div className="lines"><strong dir="auto" title={file.name}>{file.name}</strong><small>{size(file.size)}</small></div>
              <button className="icon-btn" aria-label={`移除 ${file.name}`} disabled={locked}
                onClick={() => app.removeFile(file.id)}><X /></button>
            </div>)}
          </div>}
      <div className="send-bar">
        <div className="recipient">
          <span>发送至</span>
          {app.sending
            ? <strong dir="auto">{app.progress?.direction === 'send' ? app.progress.name : '等待对方接收'}</strong>
            : app.selected
            ? <strong title={app.selected.host} dir="auto">{app.selected.name || app.selected.host}</strong>
            : <span>尚未选择设备</span>}
        </div>
        <button className="btn primary send" disabled={locked || !app.running || !app.selected || !!app.offer || count === 0}
          onClick={app.send}>
          <Send />{app.sending ? '正在发送' : '发送文件'}{count > 0 && <span>· {size(total)}</span>}
        </button>
        {desktop && <SafetyNote />}
      </div>
    </section>
  )
}

function Transfers({ app }: { app: Share }) {
  const [confirm, setConfirm] = useState(false)
  return (
    <section className="panel records">
      <div className="panel-head">
        <h2><History />本次会话</h2>
        {app.history.length > 0 && (confirm
          ? <div className="actions">
              <button className="link" onClick={() => setConfirm(false)}>取消</button>
              <button className="link danger" onClick={() => { app.clearHistory(); setConfirm(false) }}>确认清空</button>
            </div>
          : <button className="link muted" onClick={() => setConfirm(true)}><Trash2 />清空记录</button>)}
      </div>
      {app.history.length === 0
        ? <div className="empty">
            <span className="history-icon"><Inbox size={35}/></span>
            <h3>暂无传输记录</h3><p>发送或接收文件后，记录会显示在这里。</p>
          </div>
        : <ul>
            {app.history.map(entry => {
              const sending = entry.direction === 'send'
              const date = new Date(entry.at)
              return <li key={entry.id}>
                <span className={`file-icon ${sending ? 'blue' : 'mint'}`}>{sending ? <ArrowUpRight/> : <ArrowDownLeft/>}</span>
                <div className="lines">
                  <strong>{sending ? '发送至' : '接收自'} <bdi>{entry.name}</bdi></strong>
                  <small>{entry.count} 个文件 · {size(entry.bytes)}</small>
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

function MobileInbox({ app }: { app: Share }) {
  const [files, setFiles] = useState<ShareFile[]>([])
  const [refresh, setRefresh] = useState(0)
  const [loading, setLoading] = useState(true)
  const [failure, setFailure] = useState('')
  const [saving, setSaving] = useState<string | null>(null)
  const lastReceipt = app.history.find(item => item.direction === 'recv' && item.ok)?.id
  useEffect(() => {
    let stale = false
    setLoading(true)
    setFailure('')
    void app.listInbox()
      .then(items => { if (!stale) setFiles(items) })
      .catch(err => { if (!stale) setFailure(err instanceof Error ? err.message : String(err)) })
      .finally(() => { if (!stale) setLoading(false) })
    return () => { stale = true }
  }, [app.listInbox, refresh, lastReceipt])

  return <section className="pref inbox" aria-label="收件箱" aria-busy={loading}>
    <div className="panel-head">
      <h2><Inbox />收件箱{!failure && !loading && <span className="count">{files.length}</span>}</h2>
      <button className="link" onClick={() => setRefresh(n => n + 1)} disabled={loading || !!saving}>
        <RefreshCw className={loading ? 'spin' : ''} />刷新
      </button>
    </div>
    {failure ? <p role="alert" className="danger">{failure}</p>
      : loading ? <p role="status">正在读取文件…</p>
      : files.length === 0 ? <p>收到的文件会保存在这里。</p>
      : <>
        <p>选择「另存为」，将文件复制到其他位置。</p>
        <ul className="inbox-files">
          {files.map(file => <li className="file-row" key={file.id}>
            <FileType file={file} />
            <div className="lines"><strong dir="auto">{file.name}</strong><small>{size(file.size)}</small></div>
            <button className="link" aria-label={'另存为 ' + file.name} disabled={!!saving}
              onClick={async () => {
                setSaving(file.id)
                try { await app.exportFile(file.id) } finally { setSaving(null) }
              }}>
              {saving === file.id ? <LoaderCircle className="spin" /> : <Download />}另存为
            </button>
          </li>)}
        </ul>
      </>}
  </section>
}

function AutostartSetting({ app }: { app: Share }) {
  const [state, setState] = useState<LoginState>({ enabled: null })
  const [busy, setBusy] = useState(true)
  const pending = useRef(false)
  const access = app.autostart
  const sync = useCallback(async (enabled?: boolean) => {
    if (pending.current) return
    pending.current = true
    setBusy(true)
    try {
      setState(await syncAutostart(access, enabled))
    } finally {
      pending.current = false
      setBusy(false)
    }
  }, [access])
  useEffect(() => {
    const refresh = () => { void sync() }
    refresh()
    window.addEventListener('focus', refresh)
    return () => window.removeEventListener('focus', refresh)
  }, [sync])
  const label = '登录时自动启动'
  return <div className="pref tray-row" aria-busy={busy}>
    <div>
      <h2><Power />{label}</h2>
      <p>{app.tray ? '登录后在系统托盘中启动。' : '登录后打开主窗口。'}局域网共享仍需手动开启。</p>
      {state.error && <p role="alert" className="error-detail">{state.error}</p>}
    </div>
    {state.enabled === null
      ? busy ? <LoaderCircle className="spin" aria-label="正在读取启动项" />
        : <button className="link" onClick={() => void sync()}><RefreshCw />重试</button>
      : <Switch label={label} on={state.enabled} disabled={busy} toggle={() => void sync(!state.enabled)} />}
  </div>
}

function Preferences({ app }: { app: Share }) {
  const [draft, setDraft] = useState<string | null>(null)
  const name = draft ?? app.name
  const edited = name.trim() !== app.name && name.trim().length > 0
  const locked = !app.available || app.busy || app.sending
  const networkLocked = locked || app.running
  return (
    <section className="panel preferences">
      {app.running && <p className="pref-info">先关闭共享，才能修改设备名称{!app.mobile && '和接收文件夹'}。</p>}
      <div className="pref">
        <h2><PencilLine />设备名称</h2>
        <p>开启共享后，附近设备将看到这个名称。</p>
        <form onSubmit={event => {
          event.preventDefault()
          if (edited && !networkLocked) app.saveName(name.trim())
        }}>
          <input aria-label="设备名称" required value={name} disabled={networkLocked} placeholder="输入设备名称"
            onChange={event => setDraft(event.target.value)} />
          <button className="btn primary" type="submit" disabled={networkLocked || !edited}>保存</button>
        </form>
      </div>
      {app.mobile ? <MobileInbox app={app} /> : <div className="pref">
        <h2><FolderOpen />接收文件夹</h2>
        <p className="dir">{app.saveDir || '尚未设置'}</p>
        <div className="actions">
          <button className="btn subtle" disabled={networkLocked} onClick={app.chooseFolder}>更改位置</button>
          <button className="btn subtle" disabled={!app.available || !app.saveDir} onClick={app.openFolder}>打开文件夹</button>
        </div>
      </div>}
      {!app.mobile && <div className="pref tray-row">
        <div>
          <h2><Monitor />启用系统托盘</h2>
          <p>{!app.traySupported ? '当前环境未提供系统托盘。'
            : app.tray ? '关闭窗口后保留托盘图标，可从菜单启停共享或退出应用。'
            : '关闭窗口会退出应用并停止共享。'}</p>
        </div>
        <Switch label="启用系统托盘" on={app.tray} disabled={locked || !app.traySupported} toggle={() => app.setTray(!app.tray)} />
      </div>}
      {!app.mobile && app.platform !== 'web' && <AutostartSetting app={app} />}
    </section>
  )
}

function Activity({ app }: { app: Share }) {
  const p = app.progress
  const sending = p ? p.direction === 'send' : app.sending
  if (!p && !sending) return null
  const fraction = p && p.total > 0 ? Math.min(1, p.bytes / p.total) : undefined
  return (
    <section className="activity" aria-label="当前传输">
      <div>
        <div className="activity-line">
          <strong>{p ? sending ? '正在发送' : '正在接收' : '等待对方接收'}{p?.name && <> · <bdi>{p.name}</bdi></>}</strong>
          {p && <small>{Math.max(0, p.speed).toFixed(1)} MB/s</small>}
        </div>
        <progress value={fraction} max={1} aria-label="传输进度" />
        {p && <div className="activity-line"><span dir="auto">{p.file}</span>
          <small>{size(p.bytes)} / {size(p.total)}</small></div>}
      </div>
      {sending && <button onClick={app.cancel} className="link danger">取消发送</button>}
    </section>
  )
}

function OfferDialog({ offer, answer, windowButtons }: {
  offer: Incoming; answer: Share['answer']; windowButtons: boolean
}) {
  const dialog = useRef<HTMLDialogElement>(null)
  const remaining = () => Math.max(0, Math.ceil((offer.expiresAt - Date.now()) / 1000))
  const [seconds, setSeconds] = useState(remaining)
  const [sent, setSent] = useState(false)
  useEffect(() => {
    const node = dialog.current!
    node.showModal()
    const timer = window.setInterval(() => setSeconds(remaining()), 250)
    return () => {
      window.clearInterval(timer)
      node.close()
    }
  }, [offer.expiresAt])
  function respond(accept: boolean) {
    if (!sent) {
      setSent(true)
      answer(accept && remaining() > 0)
    }
  }
  return (
    <dialog className="offer" ref={dialog} aria-labelledby="offer-title"
      onCancel={event => { event.preventDefault(); respond(false) }}>
      <div className="offer-content">
        <span className="history-icon"><Inbox size={30}/></span>
        <h2 id="offer-title">收到文件请求</h2>
        <strong dir="auto">{offer.name || '未命名设备'}</strong>
        <p>{offer.host}</p>
        <div className="package">{offer.count} 个文件 · {size(offer.bytes)}</div>
        <p>请确认发送方身份。{seconds} 秒后自动拒绝。</p>
        <div className="actions">
          <button disabled={sent} className="btn subtle" onClick={() => respond(false)}>拒绝</button>
          <button disabled={sent || seconds === 0} className="btn primary" onClick={() => respond(true)}>接收</button>
        </div>
      </div>
      {windowButtons && <div className="offer-caption" data-tauri-drag-region="deep">
        <WindowButtons />
      </div>}
    </dialog>
  )
}

export default function App() {
  const app = useShare()
  const [page, setPage] = useState<Page>('share')
  const title = pages.find(item => item.id === page)!.title
  useEffect(() => {
    if (app.dragging) setPage('share')
  }, [app.dragging])

  const desktop = !app.mobile
  const brandName = <div className="brand"><img src={brand} alt="" draggable={false} />{app.productName}</div>
  const navigation = (
    <nav aria-label="主导航">
      {pages.map(({ id, title, icon: Icon }) => <button key={id} onClick={() => setPage(id)}
        aria-current={id === page ? 'page' : undefined}>
        <Icon />{title}
      </button>)}
    </nav>
  )
  const service = (
    <div className="service">
      <span className={app.running ? 'dot active' : 'dot'} />
      <span>{app.busy ? '处理中' : app.running ? '共享中' : '共享已关闭'}</span>
      <Switch label="局域网共享" on={app.running}
        disabled={!app.available || app.busy || app.sending} toggle={app.toggleService} />
    </div>
  )
  const hasButtons = app.platform === 'windows' || app.platform === 'linux'
  return (
    <div className={desktop ? 'app desktop' : 'app native-mobile'} data-platform={app.platform}>
      {desktop ? <header className="titlebar" data-tauri-drag-region="deep">
        {brandName}
        {navigation}
        {service}
        {hasButtons && <div className={app.offer ? 'hidden-caption' : undefined}><WindowButtons /></div>}
      </header> : <aside className="rail">
        {brandName}
        {navigation}
      </aside>}
      <main aria-label={title}>
        {!desktop && <header className="page-head">
          <div>
            <h1><img className="compact-only" src={brand} alt=""/>{title}</h1>
            <span className="compact-only local-name" dir="auto">{app.name}</span>
          </div>
          {service}
        </header>}

        {!app.available && (app.revision >= 0 || app.error) &&
          <div role="status" className="unavailable">
            <AlertCircle/>
            {app.error || '暂时无法启动局域网共享，请检查网络连接和应用权限。'}
          </div>}
        <Activity app={app} />
        {page === 'share' && <div className={app.sending ? 'workspace sending' : 'workspace'}>
          <Nearby app={app} desktop={desktop} edit={() => setPage('settings')} />
          <Composer app={app} desktop={desktop} />
        </div>}
        {page === 'history' && <Transfers app={app} />}
        {page === 'settings' && <Preferences app={app} />}
      </main>

      {app.offer && <OfferDialog key={app.offer.offerId} offer={app.offer} answer={app.answer} windowButtons={hasButtons} />}
      {app.dragging && !app.sending && !app.offer && <div className="drop-cover">
        <div><Upload size={30} /><strong>松开以添加文件</strong></div>
      </div>}
      {app.available && (app.error || app.notice) &&
        <div role={app.error ? 'alert' : 'status'} className={app.error ? 'toast failed' : 'toast'}>
          {app.error ? <CircleX/> : <CheckCircle2/>}
          <span>{app.error || app.notice}</span>
          <button className="icon-btn" aria-label="关闭提示" onClick={app.dismiss}><X /></button>
        </div>}
    </div>
  )
}
