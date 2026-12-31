import { renderToStaticMarkup } from 'react-dom/server'
import { expect, it } from 'vitest'
import App from '../../src/app/App'
import type { SharePort } from '../../src/platform/port'
import { createTestPort, desktop, mobile } from '../fixtures/hosts'

function renderApp(initial: SharePort['initial']) {
  return renderToStaticMarkup(<App port={createTestPort(initial)} productName="Test" />)
}

it('switches navigation while keeping the same shared controls', () => {
  const wide = renderApp(desktop)
  const compact = renderApp(mobile)
  expect(wide).toContain('class="titlebar"')
  expect(wide).not.toContain('class="rail"')
  expect(compact).toContain('class="rail"')
  expect(compact).not.toContain('class="titlebar"')
  for (const markup of [wide, compact]) {
    expect(markup).toContain('aria-label="主导航"')
    expect(markup).toContain('aria-label="局域网共享"')
    expect(markup).toContain('尚未选择设备')
  }
})
