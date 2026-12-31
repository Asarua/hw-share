import type { SharePort } from '../../platform/port'

export type LoginState = { enabled: boolean | null; error?: string }

export async function syncAutostart(
  access: NonNullable<SharePort['autostart']>, requested?: boolean,
): Promise<LoginState> {
  const failed = '未能更改自动启动设置，请检查系统启动项权限。'
  try {
    const enabled = await access(requested)
    return requested === undefined || enabled === requested ? { enabled } : { enabled, error: failed }
  } catch {
    if (requested !== undefined) {
      // A failed registration can still have changed the OS entry.
      try {
        return { enabled: await access(), error: failed }
      } catch { /* State unknown until a successful read. */ }
    }
    return { enabled: null, error: '无法读取自动启动状态，请重试。' }
  }
}
