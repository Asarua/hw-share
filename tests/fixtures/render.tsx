import { act, type ReactNode } from 'react'
import { createRoot } from 'react-dom/client'
import { afterEach, vi } from 'vitest'

const roots = new Map<HTMLElement, ReturnType<typeof createRoot>>()

export async function render(ui: ReactNode) {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  const container = document.body.appendChild(document.createElement('div'))
  const root = createRoot(container)
  roots.set(container, root)
  await act(async () => root.render(ui))
  return container
}

afterEach(async () => {
  await act(async () => {
    for (const [container, root] of roots) {
      root.unmount()
      container.remove()
    }
  })
  roots.clear()
  vi.unstubAllGlobals()
})
