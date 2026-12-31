import type { Progress } from '../../generated/contracts'

export function sendStatus(progress: Progress | null) {
  return progress ? '正在发送' : '等待对方接收'
}
