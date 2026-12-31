import { File, FileArchive, FileAudio, FileImage, FileText, FileVideo } from 'lucide-react'
import type { ShareFile } from '../generated/contracts'
import { formatSize } from './format'

export function FileSummary({ file, tooltip }: { file: ShareFile; tooltip?: boolean }) {
  const ext = file.name.includes('.') ? file.name.split('.').pop()?.toLowerCase() : ''
  const [Icon, color] = /^(png|jpe?g|heic|webp|gif|bmp|svg)$/.test(ext ?? '') ? [FileImage, 'mint'] as const
    : /^(zip|gz|7z|tar|rar)$/.test(ext ?? '') ? [FileArchive, 'amber'] as const
    : /^(mp3|flac|wav|aac|m4a)$/.test(ext ?? '') ? [FileAudio, 'purple'] as const
    : /^(mp4|mov|avi|webm|mkv)$/.test(ext ?? '') ? [FileVideo, 'purple'] as const
    : /^(pdf|docx?|xlsx?|txt|md|pptx?)$/.test(ext ?? '') ? [FileText, 'blue'] as const
    : [File, 'neutral'] as const
  return <>
    <span className={`file-icon ${color}`}><Icon /></span>
    <div className="lines">
      <strong dir="auto" title={tooltip ? file.name : undefined}>{file.name}</strong>
      <small>{formatSize(file.size)}</small>
    </div>
  </>
}
