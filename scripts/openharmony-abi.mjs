import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { noticeFiles } from './package-notices.mjs'

// Validate path components before preparing a local project, even outside CI.
const cli = process.argv[1] === fileURLToPath(import.meta.url)
const matrix = cli && process.argv[2] === '--matrix'
const manifest = JSON.parse(readFileSync(matrix ? 0 : new URL('../config/build-targets.json', import.meta.url), 'utf8'))
export const targets = Object.create(null)
for (const row of manifest.openharmony) {
  const { abi, target, triple, nightly } = row
  if (![abi, target, triple].every(s => typeof s === 'string') || !/^[a-z0-9][a-z0-9_-]*$/.test(abi) ||
      !/^[a-z0-9_]+(?:-[a-z0-9_]+)+-ohos$/.test(target) || !/^[a-z0-9_]+-linux-ohos$/.test(triple) ||
      (nightly !== undefined && (typeof nightly !== 'string' || !/^nightly-\d{4}-\d{2}-\d{2}$/.test(nightly))) ||
      Object.hasOwn(targets, abi) || ![32, 64].includes(row.bits) ||
      !Number.isInteger(row.machine) || row.machine < 1 || row.machine > 65535) {
    throw new Error('OpenHarmony 构建清单包含不合法的架构信息。')
  }
  targets[abi] = row
}

export function selectAbis(command, args) {
  const names = Object.keys(targets)
  const single = command === 'prepare' || command === 'types'
  if (!args.length) return single || command === 'types:check' ? ['arm64-v8a'] : names.filter(abi => !targets[abi].nightly)
  if (!single && args.length === 1 && args[0] === 'all') return names
  if (args.length === 1 && Object.hasOwn(targets, args[0])) return args
  throw new Error('每次指定一个 ABI，可选 ' + names.join('、') +
    (single ? '。' : '，或使用 all 逐个构建。'))
}

export function checkElf(abi, bytes) {
  const { bits, machine, flags } = targets[abi]
  if (bytes.length < (bits === 32 ? 52 : 64) || bytes.readUInt32BE(0) !== 0x7f454c46 ||
      bytes[4] !== (bits === 64 ? 2 : 1) || bytes[5] !== 1 ||
      bytes.readUInt16LE(16) !== 3 || bytes.readUInt16LE(18) !== machine) {
    throw new Error('原生库 ELF 架构不匹配，期望 ' + abi)
  }
  // Reject incompatible calling conventions even when the ELF machine matches.
  if (flags && (bytes.readUInt32LE(bits === 32 ? 36 : 48) & flags.mask) !== flags.value) {
    throw new Error(abi + ' 原生库需要使用 ' + flags.name + ' ABI。')
  }
}

export function checkEntries(abi, files) {
  const lib = 'libs/' + abi + '/libhwshare.so'
  const native = files.filter(name => name.endsWith('.so'))
  if (native.length !== 1 || native[0] !== lib ||
      !['module.json', 'ets/modules.abc', 'resources/rawfile/web/index.html',
        ...noticeFiles.map(name => 'resources/rawfile/notices/' + name)]
        .every(file => files.filter(name => name === file).length === 1)) {
    throw new Error('HAP 内容与所选架构不匹配或资源不完整，期望 ' + lib)
  }
  return lib
}

export function checkIdentity(app, expected) {
  for (const key of ['bundleName', 'versionName', 'versionCode']) {
    if (app?.[key] !== expected[key]) throw new Error('HAP ' + key + ' 不匹配。')
  }
}

// The release job reads the ZIP without extracting files. Reuse exactly the
// same package, identity and ELF checks as local builds on untrusted artifacts.
if (cli && !matrix) {
  const { abi, files, app, expected, header } = JSON.parse(readFileSync(0, 'utf8'))
  checkEntries(abi, files)
  checkIdentity(app, expected)
  checkElf(abi, Buffer.from(header, 'hex'))
}
