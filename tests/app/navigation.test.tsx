// @vitest-environment jsdom
import { act } from 'react'
import { expect, it } from 'vitest'
import App from '../../src/app/App'
import { desktop, mobile } from '../fixtures/hosts'
import { render } from '../fixtures/render'
import { sessionPort } from '../fixtures/session'

it.each([desktop, mobile])('retains only a live manual choice across pages on $platform', async initial => {
  const { port, state, publish } = sessionPort(initial)
  const peer = { id: 'chosen', host: '192.0.2.1', name: 'Phone', kind: 'phone', port: 5684 } as const
  state.running = state.actions.canSend = true
  state.peers = [peer]
  state.files = [{ id: 'example', name: 'example.txt', size: 4 }]
  const root = await render(<App port={port} productName="Test" />)
  const [share, history, settings] = root.querySelectorAll<HTMLButtonElement>('nav button')
  const send = () => root.querySelector<HTMLButtonElement>('.send')!
  expect(send().disabled).toBe(true)
  await act(async () => root.querySelector<HTMLButtonElement>('.device')!.click())
  await act(async () => history.click())
  await act(async () => share.click())
  expect(send().disabled).toBe(false)
  await act(async () => settings.click())
  await publish({ peers: [] })
  await publish({ peers: [peer] })
  await act(async () => share.click())
  expect(send().disabled).toBe(true)
  expect(port.subscribe).toHaveBeenCalledOnce()
  expect(port.request.mock.calls.some(([action]) => action.op === 'send')).toBe(false)
})

it('opens the desktop queue for new shell grants without starting sharing or sending', async () => {
  const { port, publish } = sessionPort(desktop)
  const root = await render(<App port={port} productName="Test" />)
  const [share, history, settings] = root.querySelectorAll<HTMLButtonElement>('nav button')
  const chosen = { id: '1', name: '示例 1.txt', size: 4 }
  const next = { id: '2', name: '示例 2.txt', size: 8 }
  await act(async () => settings.click())
  await publish({ files: [chosen, next] })
  expect(share.getAttribute('aria-current')).toBe('page')
  expect(root.querySelector('.composer')?.textContent).toContain(chosen.name)
  expect(root.querySelector<HTMLButtonElement>('.send')!.disabled).toBe(true)
  await act(async () => history.click())
  await publish({ files: [{ ...chosen }, { ...next }] })
  await publish({ files: [chosen] })
  expect(history.getAttribute('aria-current')).toBe('page')
  await publish({ files: [{ ...chosen, id: '3' }] })
  expect(share.getAttribute('aria-current')).toBe('page')
  expect(port.request.mock.calls.map(([a]) => a.op)).toEqual(['snapshot'])
})
