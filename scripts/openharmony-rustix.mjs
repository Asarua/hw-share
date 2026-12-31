// rustix 1.1.7 uses its libc backend on LoongArch. OHOS uses the musl
// filesystem ABI, but the backend's musl cfgs currently exclude target_env=ohos.
// Use Cargo's path override for this target only. Keep the registry and lockfile intact.
import { execFileSync } from 'node:child_process'
import { cpSync, existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'

let config
export function rustixOverride(root, output, target, toolchain) {
  if (config) return config
  const metadata = JSON.parse(execFileSync('cargo', [
    ...toolchain, 'metadata', '--locked', '--format-version=1', '--filter-platform', target,
  ], { cwd: root, maxBuffer: 16 * 1024 * 1024 }))
  const dep = metadata.packages.find(p => p.name === 'rustix' && p.version === '1.1.7')
  if (!dep) throw new Error('请核对新版 rustix 在 LoongArch64 OHOS 下的 musl 支持。')
  const folder = join(output, 'loongarch64', 'rustix-' + dep.version)
  const source = dirname(dep.manifest_path)
  mkdirSync(dirname(folder), { recursive: true })
  if (!existsSync(join(folder, 'Cargo.toml'))) cpSync(source, folder, { recursive: true })
  for (const [name, expected] of [['types.rs', 4], ['syscalls.rs', 2]]) {
    const file = join('src/backend/libc/fs', name)
    const text = readFileSync(join(source, file), 'utf8')
    const condition = 'target_env = "musl"'
    if (text.split(condition).length !== expected + 1) throw new Error('rustix cfg 已变化，请复核 ' + name)
    const patched = text.replaceAll(condition, 'any(target_env = "musl", target_env = "ohos")')
    const dest = join(folder, file)
    if (readFileSync(dest, 'utf8') !== patched) writeFileSync(dest, patched)
  }
  config = 'paths = [' + JSON.stringify(folder) + ']'
  return config
}
