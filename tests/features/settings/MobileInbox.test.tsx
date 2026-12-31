// @vitest-environment jsdom
import { act } from 'react'
import { expect, it, vi } from 'vitest'
import App from '../../../src/app/App'
import { mobile } from '../../fixtures/hosts'
import { render } from '../../fixtures/render'
import { sessionPort } from '../../fixtures/session'

it('refreshes the open inbox after an interrupted batch and shows persisted totals', async () => {
  const { port, state, publish } = sessionPort(mobile)
  state.capabilities.inbox = true
  const listInbox = vi.fn(async () => [{ id: 'one', name: 'one.txt', size: 3 }]).mockResolvedValueOnce([])
  const root = await render(<App port={{ ...port, listInbox }} productName="Test" />)
  const [, history, settings] = root.querySelectorAll<HTMLButtonElement>('nav button')
  await act(async () => settings.click())
  expect(listInbox).toHaveBeenCalledOnce()
  await publish({ history: [{
    id: 'batch', direction: 'recv', name: 'Computer', count: 1, bytes: 3, at: 10, ok: false,
    error: '接收中断，已保存 1 个文件，共 2 个。',
  }] })
  expect(listInbox).toHaveBeenCalledTimes(2)
  expect(root.querySelector('.inbox-files')?.textContent).toContain('one.txt')
  await act(async () => history.click())
  expect(root.querySelector('.records small')?.textContent).toBe('已保存 1 个文件 · 3 B')
  expect(root.querySelector('.records .result')?.textContent).toContain('未完成')
})
