import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { Inbox } from 'lucide-react'
import type { Offer } from '../../generated/contracts'
import type { WindowControls } from '../../platform/port'
import { WindowButtons } from '../../shared/WindowButtons'
import { formatSize } from '../../shared/format'

type OfferProps = {
  offer: Offer
  answer: (accept: boolean) => Promise<void>
  controls?: WindowControls
}

// Older WebKit has no modal top layer. Keep keyboard focus on the offer until it is withdrawn.
function showFallback(node: HTMLDialogElement) {
  const previous = document.activeElement
  const overflow = document.body.style.overflow
  const focusFirst = () => (node.querySelector<HTMLButtonElement>('button:enabled') ?? node).focus()
  function keepFocus(event: FocusEvent) {
    if (!node.contains(event.target as Node)) focusFirst()
  }
  function keyDown(event: KeyboardEvent) {
    if (event.key === 'Escape') {
      event.preventDefault()
      node.dispatchEvent(new Event('cancel', { cancelable: true }))
    } else if (event.key === 'Tab') {
      event.preventDefault()
      const buttons = Array.from(node.querySelectorAll<HTMLButtonElement>('button:enabled'))
      const current = buttons.findIndex(button => button === document.activeElement)
      const next = event.shiftKey ? (current <= 0 ? buttons.length - 1 : current - 1) : current + 1
      const target = buttons[next] ?? buttons[0] ?? node
      target.focus()
    }
  }
  document.body.style.overflow = 'hidden'
  document.addEventListener('focusin', keepFocus)
  document.addEventListener('keydown', keyDown)
  focusFirst()
  return () => {
    document.removeEventListener('keydown', keyDown)
    document.removeEventListener('focusin', keepFocus)
    document.body.style.overflow = overflow
    if (previous instanceof HTMLElement) previous.focus({ preventScroll: true })
  }
}

export function OfferDialog({ offer, answer, controls }: OfferProps) {
  const dialog = useRef<HTMLDialogElement>(null)
  const remaining = () => Math.max(0, Math.ceil((offer.expiresAt - Date.now()) / 1000))
  const [seconds, setSeconds] = useState(remaining)
  const [sent, setSent] = useState(false)
  const [failure, setFailure] = useState('')
  const native = typeof HTMLDialogElement !== 'undefined' && typeof HTMLDialogElement.prototype.showModal === 'function'

  useLayoutEffect(() => {
    const node = dialog.current!
    if (!native) return showFallback(node)
    node.showModal()
    return () => node.close()
  }, [native])

  useEffect(() => {
    const timer = window.setInterval(() => setSeconds(remaining()), 250)
    return () => window.clearInterval(timer)
  }, [offer.expiresAt])

  async function respond(accept: boolean) {
    if (sent) return
    setSent(true)
    setFailure('')
    try {
      await answer(accept && remaining() > 0)
    } catch (error) {
      setSeconds(remaining())
      setFailure(error instanceof Error && error.message ? error.message : '未能答复接收请求，请重试。')
      setSent(false)
    }
  }

  const content = (
    <dialog className="offer" ref={dialog} role="dialog" aria-modal="true" aria-labelledby="offer-title"
      open={native ? undefined : true} tabIndex={native ? undefined : -1}
      onCancel={event => { event.preventDefault(); void respond(false) }}>
      <div className="offer-content">
        <span className="history-icon"><Inbox size={30}/></span>
        <h2 id="offer-title">收到文件请求</h2>
        <strong dir="auto">{offer.name || '未命名设备'}</strong>
        <p>{offer.host}</p>
        <div className="package">{offer.count} 个文件 · {formatSize(offer.bytes)}</div>
        <p>请确认发送方身份。{seconds} 秒后自动拒绝。</p>
        {failure && <p role="alert" className="error-detail">{failure}</p>}
        <div className="actions">
          <button disabled={sent} className="btn subtle" onClick={() => respond(false)}>拒绝</button>
          <button disabled={sent || seconds === 0} className="btn primary" onClick={() => respond(true)}>接收</button>
        </div>
      </div>
      {controls && <div className="offer-caption" data-tauri-drag-region="deep">
        <WindowButtons controls={controls} />
      </div>}
    </dialog>
  )
  return native ? content : <div className="offer-backdrop">{content}</div>
}
