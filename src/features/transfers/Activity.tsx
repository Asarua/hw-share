import type { Progress } from '../../generated/contracts'
import { formatSize } from '../../shared/format'
import { sendStatus } from './status'

type ActivityProps = {
  progress: Progress | null
  cancel?: () => void
}

export function Activity({ progress, cancel }: ActivityProps) {
  const label = cancel ? '发送进度' : '接收进度'
  const title = cancel ? sendStatus(progress) : '正在接收'
  const fraction = progress && progress.total > 0 ? Math.min(1, progress.bytes / progress.total) : undefined
  return (
    <section className="activity" aria-label={label}>
      <div>
        <div className="activity-line">
          <strong>{title}{progress?.name && <> · <bdi>{progress.name}</bdi></>}</strong>
          {progress && <small>{Math.max(0, progress.speed).toFixed(1)} MB/s</small>}
        </div>
        <progress value={fraction} max={1} aria-label={label} />
        {progress && <div className="activity-line"><span dir="auto">{progress.file}</span>
          <small>{formatSize(progress.bytes)} / {formatSize(progress.total)}</small></div>}
      </div>
      {cancel && <button onClick={cancel} className="link danger">取消发送</button>}
    </section>
  )
}
