// API 12 ships a LoongArch compiler and compiler-rt, but some distributions
// omit the system import tables. Derive only the common API of both LP64
// SDKs. No executable code or SDK libraries are copied into the application.
import { execFileSync } from 'node:child_process'
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'

function exportsOf(table) {
  const symbols = new Map()
  const entry = /^\s*\d+:\s+\w+\s+\d+\s+(FUNC|OBJECT)\s+(?:GLOBAL|WEAK)\s+DEFAULT\s+\d+\s+([A-Za-z_]\w*)\s*$/gm
  for (const [, kind, name] of table.matchAll(entry)) symbols.set(name, kind)
  return symbols
}

export function sharedExports(arm, x86) {
  const other = exportsOf(x86)
  return [...exportsOf(arm)].filter(([name, kind]) => other.get(name) === kind)
}

export function loongArchImports(ndk, bin, triple, output) {
  const meta = JSON.parse(readFileSync(join(ndk, 'oh-uni-package.json'), 'utf8'))
  if (String(meta.apiVersion) !== '12') throw new Error('生成 LoongArch64 公共导入表需要 OpenHarmony API 12 SDK。')
  const sysroot = join(output, 'loongarch64', 'imports')
  const dest = join(sysroot, 'usr/lib', triple)
  mkdirSync(dest, { recursive: true })
  console.warn('LoongArch64 使用 API 12 的公共导入符号，需在目标设备上验证。可配置 OHOS_LOONGARCH64_NDK_HOME 使用专用 SDK。')
  for (const name of ['libc.so', 'libace_napi.z.so']) {
    const read = arch => execFileSync(bin('llvm-readelf'), ['--dyn-syms', '--wide',
      join(ndk, 'sysroot/usr/lib', arch + '-linux-ohos', name)], { encoding: 'utf8' })
    const symbols = sharedExports(read('aarch64'), read('x86_64'))
    if (!symbols.length) throw new Error('无法读取 OpenHarmony 公共导出符号 ' + name)
    const input = symbols.map(([symbol, kind]) => [
      kind === 'FUNC' ? '.text' : '.data',
      '.globl ' + symbol,
      '.type ' + symbol + (kind === 'FUNC' ? ',@function' : ',@object'),
      symbol + ':\n',
    ].join('\n')).join('')
    execFileSync(bin('clang'), ['--target=' + triple, '-mabi=lp64d', '-shared', '-nostdlib',
      '-Wl,-soname,' + name, '-x', 'assembler', '-', '-o', join(dest, name)], { input })
  }
  // OHOS musl provides these APIs in libc. Use linker scripts in this private sysroot.
  for (const lib of ['dl', 'm', 'pthread', 'rt', 'util']) {
    writeFileSync(join(dest, 'lib' + lib + '.so'), 'INPUT ( libc.so )\n')
  }
  const resource = execFileSync(bin('clang'), ['-print-resource-dir'], { encoding: 'utf8' }).trim()
  const crt = edge => join(resource, 'lib', triple, 'clang_rt.crt' + edge + '.o')
  return { sysroot, linkArgs: ['-nostartfiles', crt('begin'), crt('end')], imports: true }
}

// API 12 llvm-objdump reports vector instructions as <unknown>. LoongArch
// instructions are fixed-width. These LSX/LASX opcode groups cover arithmetic,
// fused operations, memory accesses, comparisons and shuffles.
// https://github.com/qemu/qemu/blob/master/target/loongarch/insns.decode
const vectorSubgroups = new Set([0x0c5, 0x0c6, 0x0c9, 0x0ca, 0x0d1, 0x0d2, 0x0d5, 0x0d6, 0x384])
function isVectorInstruction(word) {
  const op = word >>> 24
  return (op >= 0x70 && op <= 0x77) || op === 0x09 || op === 0x0a ||
    op === 0x2c || (op >= 0x30 && op <= 0x33) || vectorSubgroups.has(word >>> 20)
}

// checkElf has already verified ELF64 little-endian. Scan SHF_EXECINSTR
// sections only. The first executable LOAD also contains non-code data.
export function verifyScalarCode(bytes) {
  const table = Number(bytes.readBigUInt64LE(40))
  const stride = bytes.readUInt16LE(58)
  const count = bytes.readUInt16LE(60)
  if (table < 64 || stride !== 64 || table + count * stride > bytes.length) {
    throw new Error('LoongArch64 ELF 节表无效。')
  }
  let scanned = 0
  for (let i = 0; i < count; i++) {
    const section = table + i * stride
    if (!(bytes.readUInt32LE(section + 8) & 4)) continue
    const offset = Number(bytes.readBigUInt64LE(section + 24))
    const size = Number(bytes.readBigUInt64LE(section + 32))
    if (offset % 4 || size % 4 || offset + size > bytes.length) {
      throw new Error('LoongArch64 ELF 可执行节无效。')
    }
    for (let pos = offset; pos < offset + size; pos += 4) {
      if (isVectorInstruction(bytes.readUInt32LE(pos))) {
        throw new Error('LoongArch64 原生库包含 LSX/LASX 指令，文件偏移 0x' + pos.toString(16))
      }
    }
    scanned += size
  }
  if (!scanned) throw new Error('LoongArch64 ELF 中没有可检查的指令。')
}

export function verifyLoongArch(elf, imports) {
  const segments = [...elf.matchAll(/^\s*LOAD[ \t]+.*[ \t](0x[\da-f]+)\s*$/gmi)]
  if (!segments.length || segments.some(([, align]) => Number(align) < 16384)) {
    throw new Error('LoongArch64 加载段需要至少 16 KiB 对齐。')
  }
  if (!/\(INIT_ARRAYSZ\)\s+[1-9]\d*/.test(elf) || /\((TEXTREL|RPATH|RUNPATH)\)/.test(elf)) {
    throw new Error('LoongArch64 原生库的初始化或动态链接信息异常。')
  }
  if (imports) {
    const needed = [...elf.matchAll(/\(NEEDED\).*\[([^\]]+)\]/g)].map(([, name]) => name).sort()
    if (needed.join(',') !== 'libace_napi.z.so,libc.so') {
      throw new Error('LoongArch64 公共导入构建只允许依赖系统 N-API 和 libc。')
    }
  }
}
