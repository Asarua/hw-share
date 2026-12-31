// @vitest-environment jsdom
import { act, useState } from 'react'
import { expect, it, vi } from 'vitest'
import { OfferDialog } from '../../../src/features/transfers/OfferDialog'
import { render } from '../../fixtures/render'

const invitation = () => ({
  offerId: 'once', host: '192.0.2.1', name: 'Phone', count: 1, bytes: 1, expiresAt: Date.now() + 30_000,
})

function Prompt({ answer }: { answer: (accept: boolean) => Promise<void> }) {
  const [visible, setVisible] = useState(true)
  return visible && <OfferDialog offer={invitation()} answer={async accept => {
    await answer(accept)
    setVisible(false)
  }} />
}

it('disables acceptance when an offer has expired', async () => {
  const answer = vi.fn(async () => {})
  const root = await render(<OfferDialog offer={{ ...invitation(), expiresAt: 0 }} answer={answer} />)
  const [reject, accept] = root.querySelectorAll('button')
  expect(accept.disabled).toBe(true)
  expect(reject.disabled).toBe(false)
  await act(async () => { accept.click(); reject.click() })
  expect(answer).toHaveBeenCalledExactlyOnceWith(false)
})

it('shows delivery errors inside the offer and permits a manual retry', async () => {
  const answer = vi.fn(async (_accept: boolean) => {}).mockRejectedValueOnce(new Error('服务暂不可用'))
  const root = await render(<OfferDialog offer={invitation()} answer={answer} />)
  const [reject, accept] = root.querySelectorAll('button')
  await act(async () => accept.click())
  expect(root.querySelector('dialog [role="alert"]')?.textContent).toBe('服务暂不可用')
  expect(accept.disabled || reject.disabled).toBe(false)
  await act(async () => reject.click())
  expect(answer.mock.calls).toEqual([[true], [false]])
  expect(root.querySelector('[role="alert"]')).toBeNull()
  expect(accept.disabled && reject.disabled).toBe(true)
})

it('does not re-enable acceptance if delivery fails after the deadline', async () => {
  const offer = invitation()
  const clock = vi.spyOn(Date, 'now')
  try {
    const answer = vi.fn(async () => {
      clock.mockReturnValue(offer.expiresAt)
      throw new Error('服务超时')
    })
    const root = await render(<OfferDialog offer={offer} answer={answer} />)
    const [reject, accept] = root.querySelectorAll('button')
    await act(async () => accept.click())
    expect(answer).toHaveBeenCalledExactlyOnceWith(true)
    expect(accept.disabled).toBe(true)
    expect(reject.disabled).toBe(false)
  } finally {
    clock.mockRestore()
  }
})

it('traps focus in the fallback and restores it after Escape declines the offer', async () => {
  vi.stubGlobal('HTMLDialogElement', undefined)
  const outside = document.body.appendChild(document.createElement('button'))
  outside.focus()
  try {
    const answer = vi.fn(async () => {})
    const root = await render(<Prompt answer={answer} />)
    const [reject, accept] = root.querySelectorAll('button')
    expect(root.querySelector('.offer-backdrop [aria-modal="true"][open]')).toBeTruthy()
    expect(document.activeElement).toBe(reject)
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Tab', shiftKey: true }))
    expect(document.activeElement).toBe(accept)
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Tab' }))
    expect(document.activeElement).toBe(reject)
    outside.focus()
    expect(document.activeElement).toBe(reject)
    await act(async () => { document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' })) })
    expect(answer).toHaveBeenCalledExactlyOnceWith(false)
    expect(document.activeElement).toBe(outside)
    expect(document.body.style.overflow).toBe('')
    expect(root.querySelector('dialog')).toBeNull()
    expect(document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Tab', cancelable: true }))).toBe(true)
  } finally {
    outside.remove()
  }
})

it('uses the native dialog when available and closes it on withdrawal', async () => {
  const prototype = HTMLDialogElement.prototype
  const original = { showModal: prototype.showModal, close: prototype.close }
  const showModal = vi.fn()
  const close = vi.fn()
  Object.assign(prototype, { showModal, close })
  try {
    const answer = vi.fn(async () => {})
    const root = await render(<Prompt answer={answer} />)
    expect(showModal).toHaveBeenCalledOnce()
    expect(root.querySelector('.offer-backdrop')).toBeNull()
    const cancel = new Event('cancel', { cancelable: true })
    await act(async () => { root.querySelector('dialog')!.dispatchEvent(cancel) })
    expect(cancel.defaultPrevented).toBe(true)
    expect(answer).toHaveBeenCalledExactlyOnceWith(false)
    expect(close).toHaveBeenCalledOnce()
  } finally {
    Object.assign(prototype, original)
  }
})
