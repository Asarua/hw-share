import { describe, expect, it } from 'vitest'
import { checkElf, checkEntries, checkIdentity, selectAbis, targets } from '../../scripts/openharmony-abi.mjs'
import { noticeFiles } from '../../scripts/package-notices.mjs'

const standard = ['arm64-v8a', 'armeabi-v7a', 'x86_64']
const resources = ['module.json', 'ets/modules.abc', 'resources/rawfile/web/index.html',
  ...noticeFiles.map(file => 'resources/rawfile/notices/' + file)]

function elf(bits, machine, flags) {
  const file = Buffer.alloc(64)
  file.writeUInt32BE(0x7f454c46)
  file[4] = bits === 32 ? 1 : 2
  file[5] = 1
  file.writeUInt16LE(3, 16)
  file.writeUInt16LE(machine, 18)
  file.writeUInt32LE(flags, bits === 32 ? 36 : 48)
  return file
}

describe('OpenHarmony ABI selection', () => {
  it('keeps stable builds independent of the vendor SDK and nightly', () => {
    expect(selectAbis('check', [])).toEqual(standard)
    expect(selectAbis('build', [])).toEqual(standard)
    expect(selectAbis('build', ['all'])).toEqual([...standard, 'riscv64', 'loongarch64'])
    expect(selectAbis('prepare', [])).toEqual(['arm64-v8a'])
    expect(selectAbis('types', [])).toEqual(['arm64-v8a'])
    expect(selectAbis('types:check', ['all'])).toEqual([...standard, 'riscv64', 'loongarch64'])
    expect(selectAbis('types', ['x86_64'])).toEqual(['x86_64'])
    expect(targets.loongarch64.nightly).toMatch(/^nightly-/)
    expect(targets.riscv64.nightly).toMatch(/^nightly-/)
    expect(() => selectAbis('types', ['all'])).toThrow()
    expect(() => selectAbis('prepare', ['all'])).toThrow()
    expect(() => selectAbis('build', ['x86'])).toThrow()
    expect(() => selectAbis('build', ['../other'])).toThrow()
  })

  it.each([
    ['armeabi-v7a', 32, 40, 0x5000200],
    ['arm64-v8a', 64, 183, 0],
    ['x86_64', 64, 62, 0],
    ['riscv64', 64, 243, 5],
    ['loongarch64', 64, 258, 0x43],
  ])('validates %s and rejects stale libraries', (abi, bits, machine, flags) => {
    expect(selectAbis('build', [abi])).toEqual([abi])
    expect(() => checkElf(abi, elf(bits, machine, flags))).not.toThrow()
    expect(() => checkElf(abi, elf(bits, 3, flags))).toThrow()
    const path = 'libs/' + abi + '/libhwshare.so'
    expect(checkEntries(abi, [...resources, path])).toBe(path)
    expect(() => checkEntries(abi, [...resources, path, 'libs/other/libhwshare.so'])).toThrow()
    expect(() => checkEntries(abi, [...resources, 'libs/other/libhwshare.so'])).toThrow()
    expect(() => checkEntries(abi, [path])).toThrow()
  })

  it('requires the application identity and all notice files', () => {
    const expected = { versionName: '0.1.2', versionCode: 102, bundleName: 'com.example' }
    checkIdentity(expected, expected)
    for (const key of Object.keys(expected)) {
      expect(() => checkIdentity({ ...expected, [key]: null }, expected)).toThrow(key)
    }
    expect(noticeFiles).toContain('LICENSE')
    expect(noticeFiles).toContain('THIRD_PARTY_NOTICES.md')
    expect(noticeFiles).toContain('LICENSES/HiShare-LICENSE.md')
    const lib = 'libs/x86_64/libhwshare.so'
    expect(() => checkEntries('x86_64', [...resources, 'module.json', lib])).toThrow()
    expect(() => checkEntries('x86_64', [...resources.slice(0, -1), lib])).toThrow()
  })

  it('rejects conflicting calling conventions for ARM, RISC-V and LoongArch', () => {
    expect(() => checkElf('armeabi-v7a', elf(32, 40, 0x5000400))).toThrow(/soft-float/)
    expect(() => checkElf('loongarch64', elf(64, 258, 0x42))).toThrow(/LP64D/)
    expect(() => checkElf('riscv64', elf(64, 243, 1))).toThrow(/LP64D/)
  })
})
