import { BLOCKED_LABEL_CHAR, LABEL_TEXT_CHAR, MAX_DEVICE_NAME_CHARS } from '../../generated/contracts'

// Rust str::trim uses Unicode White_Space, including U+0085 but excluding BOM.
export function trimDeviceName(input: string) {
  const space = /\p{White_Space}/u
  let start = 0
  let end = input.length
  while (start < end && space.test(input[start])) start++
  while (end > start && space.test(input[end - 1])) end--
  return input.slice(start, end)
}

export function deviceNameError(input: string) {
  const name = trimDeviceName(input)
  if (Array.from(name).length > MAX_DEVICE_NAME_CHARS ||
      BLOCKED_LABEL_CHAR.test(name) || !LABEL_TEXT_CHAR.test(name)) {
    return '设备名称需为 1 到 ' + MAX_DEVICE_NAME_CHARS + ' 个可见字符。'
  }
  return ''
}
