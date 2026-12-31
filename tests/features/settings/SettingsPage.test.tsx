// @vitest-environment jsdom
import { act, useState } from 'react'
import { expect, it, vi } from 'vitest'
import { SettingsPage } from '../../../src/features/settings/SettingsPage'
import type { Snapshot } from '../../../src/generated/contracts'
import { nativeServices } from '../../../src/platform/port'
import { createCommands } from '../../../src/session/commands'
import { initialSnapshot } from '../../../src/session/snapshot'
import { createTestPort, desktop, mobile } from '../../fixtures/hosts'
import { render } from '../../fixtures/render'

it.each([desktop, mobile])('shows the saved name while sharing and keeps edits private on $platform', async initial => {
  const ready = initialSnapshot(initial, 'Saved')
  ready.available = true
  ready.actions.locked = false
  ready.actions.canConfigure = true
  const services = nativeServices(createTestPort(initial), ready.capabilities)
  const run = vi.fn(async () => {})
  const commands = createCommands(run)
  let publish!: (state: Snapshot) => void
  function Page() {
    const [state, setState] = useState(ready)
    publish = setState
    return <SettingsPage state={state} commands={commands} services={services} fileDialog={undefined} />
  }
  const root = await render(<Page />)
  const input = () => root.querySelector<HTMLInputElement>('input[aria-label="设备名称"]')!
  const save = () => root.querySelector<HTMLButtonElement>('button[type="submit"]')!
  await act(() => {
    const field = input()
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(field, '  Draft  ')
    field.dispatchEvent(new Event('input', { bubbles: true }))
  })
  expect(root.textContent).toContain('未保存')
  expect(root.textContent).toContain('「Saved」')
  expect(save().disabled).toBe(false)

  // A tray toggle can start sharing without touching the settings form.
  await act(() => publish({ ...ready, running: true, actions: { ...ready.actions, canConfigure: false } }))
  expect(input().disabled).toBe(true)
  expect(input().value).toBe('Saved')
  expect(save().disabled).toBe(true)
  expect(root.textContent).toContain('当前共享名称为「Saved」')
  await act(() => publish(ready))
  expect(input().value).toBe('  Draft  ')
  expect(run).not.toHaveBeenCalled()

  await act(() => save().click())
  expect(run).toHaveBeenCalledExactlyOnceWith({ op: 'saveName', name: 'Draft' }, expect.any(String))
  expect(root.textContent).toContain('未保存')
  await act(() => publish({ ...ready, name: 'Draft' }))
  expect(input().value).toBe('Draft')
  expect(root.textContent).not.toContain('未保存')
  expect(save().disabled).toBe(true)
})
