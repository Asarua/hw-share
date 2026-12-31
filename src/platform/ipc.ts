import { bind, isMessage, isWebReply, type ErrorCode, type Message } from '../generated/contracts'

export class IpcFailure extends Error {
  constructor(readonly code: ErrorCode, message: string) {
    super(message)
    this.name = 'IpcFailure'
  }
}

export function createClient(send: (message: Message) => Promise<unknown>) {
  return bind(async (message, matches) => {
    if (!isMessage(message)) throw new IpcFailure('invalidRequest', '请求无效。')
    let reply: unknown
    try {
      reply = await send(message)
    } catch (error) {
      if (error instanceof IpcFailure) throw error
      throw new IpcFailure('unavailable', '无法连接本地传输服务。')
    }
    if (isWebReply(reply, matches) && reply.id === message.id) {
      if (reply.error) throw new IpcFailure(reply.error.code, reply.error.message)
      return reply.data
    }
    const reason = message.method === 'request' ? '本地服务返回的状态无效。'
      : message.method === 'listInbox' ? '收件箱数据无效。' : '本地服务返回了无效的响应。'
    throw new IpcFailure('invalidResponse', reason)
  })
}
