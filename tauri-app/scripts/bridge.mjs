import { execFileSync } from 'node:child_process'
import { chmodSync, copyFileSync, mkdirSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { parseArgs } from 'node:util'

const root = fileURLToPath(new URL('../../', import.meta.url))
const targets = new Map([
  ['x86_64-pc-windows-msvc', 'win-x64'],
  ['aarch64-pc-windows-msvc', 'win-arm64'],
  ['x86_64-apple-darwin', 'osx-x64'],
  ['aarch64-apple-darwin', 'osx-arm64'],
  ['x86_64-unknown-linux-gnu', 'linux-x64'],
  ['aarch64-unknown-linux-gnu', 'linux-arm64'],
])

function hostTriple() {
  const info = execFileSync('rustc', ['-vV'], { encoding: 'utf8', windowsHide: true })
  const host = /^host: (\S+)/m.exec(info)?.[1]
  if (!host) throw new Error('未能识别 Rust 工具链，请使用 --target 指定平台。')
  return host
}

function main() {
  const { values, positionals } = parseArgs({
    options: { target: { type: 'string' }, 'self-test': { type: 'boolean' } },
    allowPositionals: true,
  })
  if (positionals.length > 1 || (values.target && positionals.length)) {
    throw new Error('用法：node scripts/bridge.mjs [--target <Rust triple>] [--self-test]')
  }

  const explicit = values.target || positionals[0]
  const platform = process.env.TAURI_ENV_PLATFORM
  const target = explicit || process.env.TAURI_ENV_TARGET_TRIPLE
  if ((!explicit && ['android', 'ios'].includes(platform)) || /-(?:androideabi|android|ios)(-|$)/.test(target || '')) {
    console.log('移动平台使用原生传输适配器，跳过桌面桥接程序。')
    return
  }

  const triple = target || hostTriple()
  const rid = targets.get(triple)
  if (!rid) throw new Error('不支持的桌面目标 ' + triple + '，可选 ' + [...targets.keys()].join(', '))

  const cache = join(root, 'out', 'bridge')
  const output = join(cache, rid, 'publish')
  const binaries = join(root, 'tauri-app', 'src-tauri', 'binaries')
  const suffix = rid.startsWith('win-') ? '.exe' : ''
  const sidecar = join(binaries, 'fenxiang-bridge-' + triple + suffix)
  const options = {
    cwd: root,
    windowsHide: true,
    stdio: 'inherit',
    env: {
      ...process.env,
      DOTNET_CLI_HOME: process.env.DOTNET_CLI_HOME || join(cache, 'sdk-home'),
      DOTNET_CLI_TELEMETRY_OPTOUT: '1',
      DOTNET_GENERATE_ASPNET_CERTIFICATE: 'false',
      DOTNET_NOLOGO: '1',
    },
  }

  console.log('构建 Fenxiang.Bridge ' + rid + ' → ' + triple)
  mkdirSync(output, { recursive: true })
  execFileSync('dotnet', [
    'publish', join(root, 'Fenxiang.Bridge', 'Fenxiang.Bridge.csproj'),
    '-c', 'Release', '-r', rid, '--self-contained', 'true',
    '--artifacts-path', join(cache, rid, 'artifacts'), '-o', output,
    '-p:PublishSingleFile=true',
    '-p:IncludeNativeLibrariesForSelfExtract=true',
    '-p:EnableCompressionInSingleFile=true',
    '-p:DebugType=None', '-p:DebugSymbols=false',
  ], options)

  mkdirSync(binaries, { recursive: true })
  copyFileSync(join(output, 'fenxiang-bridge' + suffix), sidecar)
  if (!suffix) chmodSync(sidecar, 0o755)
  console.log('已生成 ' + sidecar)
  if (values['self-test']) {
    execFileSync(sidecar, ['--self-test'], {
      ...options,
      timeout: 120_000,
      env: { ...options.env, DOTNET_BUNDLE_EXTRACT_BASE_DIR: join(cache, rid, 'test-runtime') },
    })
  }
}

try {
  main()
} catch (error) {
  console.error(error.message)
  process.exitCode = 1
}
