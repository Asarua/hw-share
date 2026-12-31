import { expect, test } from 'vitest'
import { sharedExports, verifyLoongArch, verifyScalarCode } from '../../scripts/openharmony-loongarch.mjs'

test('import tables include only unambiguous definitions with a common name and kind', () => {
  const common = [
    '  2: 00001000   1 FUNC GLOBAL DEFAULT 11 open',
    '  3: 00001000   8 OBJECT WEAK DEFAULT 12 stdin',
    '  4: 00001000   1 FUNC GLOBAL DEFAULT UND unknown',
    '  5: 00001000   1 FUNC GLOBAL HIDDEN 11 hidden',
    '  6: 00001000   1 FUNC LOCAL DEFAULT 11 local',
    '  7: 00001000   1 FUNC GLOBAL DEFAULT 11 bad;name',
  ].join('\n') + '\n'
  const arm = common + '  8: 00001000 4 FUNC GLOBAL DEFAULT 11 only_arm\n  9: 00001000 4 FUNC GLOBAL DEFAULT 11 conflict\n'
  const x86 = common + '  8: 00001000 4 OBJECT GLOBAL DEFAULT 11 conflict\n'
  expect(sharedExports(arm, x86)).toEqual([['open', 'FUNC'], ['stdin', 'OBJECT']])
})

test('checks every load segment, initialization and common SDK runtime dependencies', () => {
  const elf = [
    '  LOAD  0x000000  0x00  0x00  0x8  0x8 R E 0x4000',
    '  LOAD  0x004000  0x00  0x00  0x8  0x8 RW  0x4000',
    '  0x01 (NEEDED)       Shared library: [libc.so]',
    '  0x01 (NEEDED)       Shared library: [libace_napi.z.so]',
    '  0x1b (INIT_ARRAYSZ) 72 (bytes)',
  ].join('\n')
  verifyLoongArch(elf, true)
  for (const invalid of [
    elf.replace('0x4000', '0x1000'), elf.replaceAll('LOAD', 'OTHER'),
    elf.replace('72', '0'), elf.replace('libc.so', 'wrong.so'),
    elf + '\n  0x01 (NEEDED) Shared library: [libtest.so]',
    elf + '\n  0x01 (RUNPATH) [build/lib]', elf + '\n  0x01 (TEXTREL)',
  ]) {
    expect(() => verifyLoongArch(invalid, true)).toThrow()
  }
})

// ELF64 section table followed by a constant and two executable words.
function library(instruction) {
  const bytes = Buffer.alloc(64 * 5 + 12)
  bytes.writeBigUInt64LE(64n, 40)
  bytes.writeUInt16LE(64, 58)
  bytes.writeUInt16LE(4, 60)
  for (const [i, word] of [0x2c01c060, 0x02c00000, instruction].entries()) {
    const section = (i + 2) * 64
    const offset = 320 + i * 4
    bytes.writeUInt32LE(i === 0 ? 2 : 6, section + 8)
    bytes.writeBigUInt64LE(BigInt(offset), section + 24)
    bytes.writeBigUInt64LE(4n, section + 32)
    bytes.writeUInt32LE(word, offset)
  }
  return bytes
}

test('checks all executable sections for LSX and LASX without scanning constants or rejecting scalar FP', () => {
  for (const scalar of [0x03400000, 0x0c100000, 0x0d000000, 0x38340000]) {
    verifyScalarCode(library(scalar))
  }
  // VLD and VST from a previous HAP, then indexed loads, shuffles and arithmetic.
  for (const vector of [0x2c01c060, 0x2c4040c1, 0x38400000, 0x30100000, 0x0d500000,
    0x0c500000, 0x09100000, 0x700a0000, 0x740a0000, 0x2c800000]) {
    expect(() => verifyScalarCode(library(vector))).toThrow(/LSX\/LASX.*0x148/)
  }
})

test('rejects missing or incomplete code instead of reporting a successful check', () => {
  const bytes = library(0x03400000)
  expect(() => verifyScalarCode(bytes.subarray(0, 300))).toThrow(/节表/)
  expect(() => verifyScalarCode(bytes.subarray(0, -1))).toThrow(/可执行节/)
  bytes.writeUInt16LE(2, 60)
  expect(() => verifyScalarCode(bytes)).toThrow(/没有可检查的指令/)
})
