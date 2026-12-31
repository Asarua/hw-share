import { describe, expect, it, vi } from 'vitest'
import { syncAutostart } from '../../../src/features/settings/autostart'

describe('desktop login setting', () => {
  it('reads the system value without ever enabling on first use', async () => {
    const access = vi.fn(async (value?: boolean) => value ?? false)
    expect(await syncAutostart(access)).toEqual({ enabled: false })
    expect(access.mock.calls).toEqual([[undefined]])
  })
  it('reflects the confirmed system value even when a change did not stick', async () => {
    const result = await syncAutostart(async () => false, true)
    expect(result.enabled).toBe(false)
    expect(result.error).toBeTruthy()
  })
  it('checks the system again after a failed change and does not repeat the write', async () => {
    const access = vi.fn(async (value?: boolean) => {
      if (value !== undefined) throw new Error('denied')
      return true
    })
    expect(await syncAutostart(access, false)).toMatchObject({ enabled: true, error: expect.any(String) })
    expect(access.mock.calls).toEqual([[false], []])
  })
  it('distinguishes an unavailable setting from a disabled one', async () => {
    const result = await syncAutostart(async () => { throw new Error('unavailable') })
    expect(result.enabled).toBeNull()
    expect(result.error).toBeTruthy()
  })
})
