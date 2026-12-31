import { expect, it } from 'vitest'
import { deviceNameError, trimDeviceName } from '../../../src/features/settings/deviceName'

it('trims Unicode whitespace like Rust and leaves BOM visible to validation', () => {
  expect(trimDeviceName('\u0085 设备 📱 \u3000')).toBe('设备 📱')
  expect(trimDeviceName(' \ufeffphone ')).toBe('\ufeffphone')
})

it('previews the device name limits in Unicode code points', () => {
  expect(deviceNameError('  ' + '📱'.repeat(32) + '  ')).toBe('')
  for (const bad of [' ', 'a\nb', '📱'.repeat(33)]) expect(deviceNameError(bad)).toBeTruthy()
})

it('rejects invisible names and characters removed by discovery', () => {
  for (const bad of [
    '\u200b', '\u200c \u200d\ufe0f', 'a\u2060b', 'a\u202eb', '\ufeffphone', '\u3164', '\ud800',
  ]) expect(deviceNameError(bad)).toBeTruthy()
})

it('preserves Unicode names, including emoji with joiners or variation selectors', () => {
  for (const good of ['👩\u200d💻', '设备 📱', '✈\ufe0f', 'e\u0301', '\u0085手机\u0085']) {
    expect(deviceNameError(good)).toBe('')
  }
})
