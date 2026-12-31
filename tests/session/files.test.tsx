// @vitest-environment jsdom
import { act } from 'react'
import { expect, it } from 'vitest'
import App from '../../src/app/App'
import type { Snapshot } from '../../src/generated/contracts'
import { desktop, mobile } from '../fixtures/hosts'
import { render } from '../fixtures/render'
import { sessionPort } from '../fixtures/session'

const a = { id: 'a', name: 'a.txt', size: 4 }
const b = { id: 'b', name: 'b.txt', size: 8 }

it.each([desktop, mobile])('waits for file selection and all native imports on $platform', async initial => {
  const { port, state, publish } = sessionPort(initial)
  state.running = state.actions.canSend = true
  state.peers = [{ id: 'phone', name: 'Phone', host: '192.0.2.1', kind: 'phone', port: 5684 }]
  state.files = [a]
  const root = await render(<App port={port} productName="Test" />)
  const button = (selector: string) => root.querySelector<HTMLButtonElement>(selector)!
  const click = (selector: string) => act(async () => button(selector).click())
  const add = '.composer .panel-head .link'
  const locked = () => {
    for (const selector of [add, '.composer .icon-btn', '.file-row button', '.send']) {
      expect(button(selector).disabled).toBe(true)
    }
    expect(button('[aria-label="局域网共享"]').disabled).toBe(false)
    expect(root.querySelector('.composer')?.textContent).toContain('正在添加文件')
  }
  await click('.device')
  expect(button('.send').disabled).toBe(false)
  let complete!: (state: Snapshot) => void
  port.request.mockImplementationOnce(() => new Promise(resolve => { complete = resolve }))
  await click(add)
  locked()
  await click('.send')
  await click('.composer .icon-btn')
  await click('nav button:last-child')
  await click('nav button:first-child')
  locked()
  await publish({ pendingImports: 2 })
  await act(async () => complete({ ...state }))
  await publish({ pendingImports: 1, files: [a, b] })
  locked()
  await publish({ pendingImports: 0 })
  expect(root.querySelector('.composer')?.textContent).not.toContain('正在添加文件')
  expect(button('.send').disabled).toBe(false)
  await click('.send')
  const actions = port.request.mock.calls.map(([action]) => action)
  expect(actions.filter(action => action.op === 'send' || action.op === 'clearFiles')).toEqual([
    { op: 'send', sendId: 1, peerId: 'phone', fileIds: ['a', 'b'] },
  ])
})

it('re-enables the empty drop zone on a failed picker and waits for external imports', async () => {
  const { port, publish } = sessionPort()
  const root = await render(<App port={port} productName="Test" />)
  const pick = root.querySelector<HTMLButtonElement>('.drop-zone')!
  port.request.mockRejectedValueOnce(new Error('无法读取文件'))
  await act(async () => pick.click())
  expect(pick.disabled).toBe(false)
  expect(root.querySelector('[role="alert"]')?.textContent).toContain('无法读取文件')
  await publish({ pendingImports: 1 })
  expect(pick.disabled).toBe(true)
  expect(root.querySelector('.composer')?.textContent).toContain('正在添加文件')
  await publish({ pendingImports: 0 })
  expect(pick.disabled).toBe(false)
})

it('keeps the active mobile export across pages and allows the next file only after completion', async () => {
  const { port, state } = sessionPort(mobile)
  state.capabilities.inbox = true
  const root = await render(<App port={{ ...port, listInbox: async () => [a, b] }} productName="Test" />)
  const button = (selector: string) => root.querySelector<HTMLButtonElement>(selector)!
  const click = (selector: string) => act(async () => button(selector).click())
  const settings = 'nav button:last-child'
  const second = '[aria-label="另存为 b.txt"]'
  await click(settings)
  let complete!: (state: Snapshot) => void
  port.request.mockImplementationOnce(() => new Promise(resolve => { complete = resolve }))
  await click('[aria-label="另存为 a.txt"]')
  await click('nav button:first-child')
  expect(button('.drop-zone').disabled).toBe(true)
  await click(settings)
  expect(button(second).disabled).toBe(true)
  expect(button('.inbox .panel-head .link').disabled).toBe(true)
  await click(second)
  await act(async () => complete({ ...state }))
  expect(button(second).disabled).toBe(false)
  await click(second)
  expect(port.request.mock.calls.map(([a]) => a).filter(a => a.op === 'export')).toEqual([
    { op: 'export', id: 'a' }, { op: 'export', id: 'b' },
  ])
})
