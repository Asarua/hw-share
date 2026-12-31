export function formatSize(bytes: number) {
  const units = ['B', 'KB', 'MB', 'GB', 'TB']
  if (!Number.isFinite(bytes) || bytes < 0) return '大小未知'
  const index = Math.min(units.length - 1, Math.floor(Math.log2(Math.max(1, bytes)) / 10))
  return `${Number((bytes / 1024 ** index).toFixed(1))} ${units[index]}`
}
