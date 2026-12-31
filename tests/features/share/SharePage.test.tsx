import { renderToStaticMarkup } from 'react-dom/server'
import { expect, it } from 'vitest'
import { SharePage } from '../../../src/features/share/SharePage'
import { useSharing } from '../../../src/features/share/useSharing'
import { createCommands } from '../../../src/session/commands'
import { initialSnapshot } from '../../../src/session/snapshot'
import { desktop, mobile } from '../../fixtures/hosts'

it.each([desktop, mobile])('requires manual selection on $platform', initial => {
  const state = initialSnapshot(initial, 'Test')
  state.running = state.available = true
  state.actions = { locked: false, canScan: true, canSend: true, canConfigure: false }
  state.peers = [{ id: 'only', host: '192.0.2.1', name: 'Phone', kind: 'phone', port: 5684 }]
  state.files = [{ id: 'item', name: 'example.txt', size: 20 }]
  const commands = createCommands(async () => {})
  function Page() {
    const sharing = useSharing(state, commands)
    return <SharePage state={state} sharing={sharing} commands={commands} edit={() => {}} />
  }
  const markup = renderToStaticMarkup(<Page />)
  expect(markup).toContain('aria-pressed="false"')
  expect(markup).toMatch(/<button class="btn primary send"[^>]*disabled/)
})
