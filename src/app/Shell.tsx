import type { ReactNode } from 'react'
import { History, Send, Settings2 } from 'lucide-react'
import brand from '../../brand.svg'
import type { Snapshot } from '../generated/contracts'
import type { WindowControls } from '../platform/port'
import { Switch } from '../shared/Switch'
import { WindowButtons } from '../shared/WindowButtons'

const pages = [
  { id: 'share', title: '传送文件', icon: Send },
  { id: 'history', title: '传输记录', icon: History },
  { id: 'settings', title: '偏好设置', icon: Settings2 },
] as const
export type Page = typeof pages[number]['id']

type ShellProps = {
  productName: string
  page: Page
  navigate: (page: Page) => void
  state: Snapshot
  controls?: WindowControls
  toggleService: () => void
  children: ReactNode
  overlays: ReactNode
}

export function Shell({ productName, page, navigate, state, controls, toggleService, children, overlays }: ShellProps) {
  const title = pages.find(item => item.id === page)!.title
  const navigation = (
    <nav aria-label="主导航">
      {pages.map(({ id, title, icon: Icon }) => <button key={id} onClick={() => navigate(id)}
        aria-current={id === page ? 'page' : undefined}>
        <Icon />{title}
      </button>)}
    </nav>
  )
  const service = (
    <div className="service">
      <span>{state.busy ? '处理中' : state.running ? '共享中' : '共享已关闭'}</span>
      <Switch label="局域网共享" on={state.running}
        disabled={state.actions.locked} toggle={toggleService} />
    </div>
  )

  return (
    <div className={state.mobile ? 'app native-mobile' : 'app desktop'} data-platform={state.platform}>
      {!state.mobile ? <header className="titlebar" data-tauri-drag-region="deep">
        <div className="brand"><img src={brand} alt="" draggable={false} />{productName}</div>
        {navigation}
        {service}
        {controls && <div className={state.offer ? 'hidden-caption' : undefined}><WindowButtons controls={controls} /></div>}
      </header> : <aside className="rail">
        {navigation}
      </aside>}
      <main aria-label={title}>
        {state.mobile && <header className="page-head">
          <div>
            <h1><img className="compact-only" src={brand} alt=""/>{title}</h1>
            <span className="compact-only local-name" dir="auto">{state.name}</span>
          </div>
          {service}
        </header>}
        {children}
      </main>
      {overlays}
    </div>
  )
}
