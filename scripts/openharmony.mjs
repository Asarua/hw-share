// Package an independent OpenHarmony Stage project per ABI, without changing global SDK settings.
import { execFileSync } from 'node:child_process'
import {
  copyFileSync, cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, unlinkSync, writeFileSync,
} from 'node:fs'
import { homedir } from 'node:os'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { rustixOverride } from './openharmony-rustix.mjs'
import { loongArchImports, verifyLoongArch, verifyScalarCode } from './openharmony-loongarch.mjs'
import { napiDeclarations } from './openharmony-types.mjs'
import { notices } from './package-notices.mjs'
import { checkElf, checkEntries, checkIdentity, selectAbis, targets } from './openharmony-abi.mjs'

const root = resolve(fileURLToPath(new URL('../', import.meta.url)))
const project = join(root, 'src-openharmony')
const page = join(root, 'dist/openharmony/index.html')
const output = join(root, 'out/openharmony')
const json = file => JSON.parse(readFileSync(file, 'utf8'))
const { version } = json(join(root, 'package.json'))
const { app } = json(join(project, 'AppScope/app.json5'))
const windows = process.platform === 'win32'
const exe = name => windows ? name + '.exe' : name

function rustToolchain(abi) {
  const { nightly } = targets[abi]
  return nightly ? ['+' + (process.env.OHOS_RUST_NIGHTLY || nightly)] : []
}

function cargo(abi, args, env = process.env) {
  const { target: rust, nightly } = targets[abi]
  const toolchain = rustToolchain(abi)
  const spec = join(project, 'targets', rust + '.json')
  const custom = nightly && existsSync(spec)
  const target = custom ? spec : rust
  const options = nightly ? ['-Zbuild-std=std,panic_abort'] : []
  if (custom) options.push('-Zjson-target-spec')
  if (abi === 'loongarch64') {
    options.push('--config', rustixOverride(root, output, target, toolchain))
    // The built-in Rust target enables LSX. Apply the baseline to every
    // target crate, including -Zbuild-std, instead of only the final linker.
    const flags = [env.CARGO_ENCODED_RUSTFLAGS, '-Ctarget-feature=-lsx'].filter(Boolean)
    env = { ...env, CARGO_ENCODED_RUSTFLAGS: flags.join('\x1f') }
  }
  execFileSync('cargo', [...toolchain, ...args, '--locked', '-p', 'hw-share-ohos', ...options, '--target', target],
    { cwd: root, stdio: 'inherit', env })
}

// Use a fresh path to re-run the derive macros even when Cargo has cached
// the crate. Never pass the type-only cfg to the release build.
function nativeTypes(abi, write) {
  mkdirSync(output, { recursive: true })
  const folder = mkdtempSync(join(output, 'napi-' + abi + '-'))
  const path = join(project, 'entry/src/main/cpp/types/libhwshare/index.d.ts')
  try {
    cargo(abi, ['check', '--lib'], { ...process.env, HW_SHARE_NAPI_TYPES: folder })
    const defs = napiDeclarations(readFileSync(join(folder, 'hw-share-ohos'), 'utf8'))
    if (existsSync(path) && readFileSync(path, 'utf8').replaceAll('\r\n', '\n') === defs) return
    if (!write) throw new Error('OpenHarmony 原生接口声明不同步，请运行 pnpm run oh:types ' + abi)
    writeFileSync(path, defs)
    console.log('已生成 ' + path)
  } finally {
    if (dirname(folder) === output) rmSync(folder, { recursive: true, force: true })
  }
}

function nativeSdk(abi) {
  const { OHOS_NDK_HOME, OHOS_BASE_SDK_HOME, OHOS_SDK_HOME, DEVECO_SDK_HOME } = process.env
  const candidates = [
    OHOS_NDK_HOME,
    OHOS_BASE_SDK_HOME && join(OHOS_BASE_SDK_HOME, '12/native'),
    OHOS_SDK_HOME && join(OHOS_SDK_HOME, '12/native'),
    OHOS_SDK_HOME && join(OHOS_SDK_HOME, 'native'),
    DEVECO_SDK_HOME && join(DEVECO_SDK_HOME, 'default/openharmony/native'),
  ]
  const base = candidates.find(dir => dir && existsSync(join(dir, 'llvm/bin', exe('clang'))))
  if (!base) throw new Error('请将 OHOS_NDK_HOME 指向包含 Clang 的 OpenHarmony native 目录。')
  const ndk = resolve(base)
  const setting = 'OHOS_' + abi.toUpperCase().replaceAll('-', '_') + '_NDK_HOME'
  const libs = process.env[setting] ? resolve(process.env[setting]) : ndk
  const bin = name => join(ndk, 'llvm/bin', exe(name))
  const sysroot = join(libs, 'sysroot')
  const { triple } = targets[abi]
  if (abi === 'loongarch64' && !process.env[setting] && !existsSync(join(sysroot, 'usr/lib', triple))) {
    return { ndk, libs, bin, ...loongArchImports(ndk, bin, triple, output) }
  }
  for (const name of ['libc.so', 'libace_napi.z.so']) {
    const path = join(sysroot, 'usr/lib', triple, name)
    if (!existsSync(path)) {
      throw new Error(abi + ' 缺少 ' + path + '，请配置对应 SDK 的 ' + setting + '。')
    }
  }
  return { ndk, libs, sysroot, bin, linkArgs: [] }
}

function verifyLibrary(abi, library, sdk) {
  const bytes = readFileSync(library)
  checkElf(abi, bytes)
  if (abi === 'loongarch64') verifyScalarCode(bytes)
  const elf = execFileSync(sdk.bin('llvm-readelf'), ['-W', '-l', '-d', '--dyn-syms', library], { encoding: 'utf8' })
  if (abi === 'loongarch64') verifyLoongArch(elf, sdk.imports)
  if (!/\(NEEDED\).*\[libace_napi\.z\.so\]/.test(elf) || !/\bUND\s+napi_module_register\b/.test(elf)) {
    throw new Error(abi + ' 原生库缺少 N-API 模块注册。')
  }
}

function compile(abi, sdk) {
  const { target: rust, triple, args = [] } = targets[abi]
  const { ndk, libs, sysroot, bin } = sdk
  const flags = [
    '--remap-path-prefix=' + root + '=.',
    '--remap-path-prefix=' + resolve(process.env.CARGO_HOME || join(homedir(), '.cargo')) + '=/cargo',
    '-Clink-arg=--target=' + triple,
    '-Clink-arg=--sysroot=' + sysroot,
    '-Lnative=' + join(sysroot, 'usr/lib', triple),
    '-Lnative=' + join(libs, 'llvm/lib', triple),
    '-Clink-arg=-Wl,-soname,libhwshare.so',
    '-Clink-arg=-Wl,--no-undefined',
    ...[...args, ...sdk.linkArgs].map(arg => '-Clink-arg=' + arg),
  ]
  if (abi === 'loongarch64') {
    // The API 12 linker predates R_LARCH_CALL36. Use the LLD shipped with rustc.
    const print = what => execFileSync('rustc', [...rustToolchain(abi), '--print', what], { encoding: 'utf8' }).trim()
    const lld = join(print('sysroot'), 'lib/rustlib', print('host-tuple'), 'bin/gcc-ld', exe('ld.lld'))
    flags.push('-Clink-arg=--ld-path=' + lld)
  }
  const linker = 'CARGO_TARGET_' + rust.toUpperCase().replaceAll('-', '_') + '_LINKER'
  cargo(abi, ['build', '--release'], {
    ...process.env, OHOS_NDK_HOME: ndk, [linker]: bin('clang'), CARGO_ENCODED_RUSTFLAGS: flags.join('\x1f'),
  })
  const metadata = execFileSync('cargo', ['metadata', '--locked', '--no-deps', '--format-version', '1'], { cwd: root })
  const library = join(JSON.parse(metadata).target_directory, rust, 'release/libhwshare.so')
  verifyLibrary(abi, library, sdk)
  return library
}

function copy(source, destination) {
  mkdirSync(dirname(destination), { recursive: true })
  copyFileSync(source, destination)
}

function prepare(abi, library, dir) {
  const entry = join(dir, 'entry')
  const raw = join(entry, 'src/main/resources/rawfile')
  // Manual DevEco preparation owns only libhwshare.so, never other native dependencies.
  for (const name of Object.keys(targets)) {
    const previous = join(entry, 'libs', name, 'libhwshare.so')
    if (name !== abi && existsSync(previous)) unlinkSync(previous)
  }
  copy(library, join(entry, 'libs', abi, 'libhwshare.so'))
  copy(page, join(raw, 'web/index.html'))
  for (const name of notices) cpSync(join(root, name), join(raw, 'notices', name), { recursive: true })
}

function runCli(command, args, cwd) {
  const opts = { cwd, stdio: 'inherit' }
  if (windows) execFileSync('cmd.exe', ['/d', '/c', command, ...args], opts)
  else execFileSync(command, args, opts)
}

function assemble(dir) {
  runCli('ohpm', ['install'], join(dir, 'entry'))
  const args = ['--mode', 'module', '-p', 'product=default', '-p', 'module=entry@default',
    '-p', 'buildMode=release', 'assembleHap', '--no-daemon']
  if (process.env.HVIGOR_JS) {
    execFileSync(process.execPath, [resolve(root, process.env.HVIGOR_JS), ...args], { cwd: dir, stdio: 'inherit' })
  } else {
    runCli('hvigorw', args, dir)
  }
}

function build(abi, library, sdk) {
  // A clean, private stage prevents Hvigor from merging stale .so files across builds.
  mkdirSync(output, { recursive: true })
  const stage = mkdtempSync(join(output, 'stage-' + abi + '-'))
  try {
    for (const file of ['AppScope', 'hvigor', 'entry/src', 'entry/build-profile.json5', 'entry/hvigorfile.ts',
      'entry/oh-package.json5', 'build-profile.json5', 'hvigorfile.ts', 'oh-package.json5']) {
      cpSync(join(project, file), join(stage, file), {
        recursive: true, filter: path => path !== join(project, 'entry/src/main/resources/rawfile'),
      })
    }
    prepare(abi, library, stage)
    assemble(stage)

    const hap = join(stage, 'entry/build/default/outputs/default/entry-default-unsigned.hap')
    const jar = process.env.JAVA_HOME ? join(process.env.JAVA_HOME, 'bin', exe('jar')) : 'jar'
    const files = execFileSync(jar, ['tf', hap], { encoding: 'utf8' }).split(/\r?\n/)
    const packaged = checkEntries(abi, files)
    execFileSync(jar, ['xf', hap, packaged, 'module.json'], { cwd: stage })
    checkIdentity(json(join(stage, 'module.json')).app, app)
    verifyLibrary(abi, join(stage, packaged), sdk)
    const dest = join(output, 'HW-Share_' + version + '_' + abi + '-unsigned.hap')
    copy(hap, dest)
    console.log('已验证 ' + dest)
  } finally {
    if (dirname(stage) === output) rmSync(stage, { recursive: true, force: true })
  }
}

const [command, ...args] = process.argv.slice(2)
const typesOnly = command === 'types' || command === 'types:check'
if (!typesOnly && !['check', 'prepare', 'build'].includes(command)) throw new Error('Unknown OpenHarmony command')
if (app.versionName !== version || !Number.isSafeInteger(app.versionCode) || app.versionCode < 1) {
  throw new Error('请检查 OpenHarmony 的 versionName 和 versionCode。')
}
if (!typesOnly && !existsSync(page)) throw new Error('请先运行 pnpm run oh:web。')
for (const abi of selectAbis(command, args)) {
  console.log('OpenHarmony ' + version + ' · ' + abi)
  nativeTypes(abi, command === 'types')
  if (typesOnly || command === 'check') continue
  const sdk = nativeSdk(abi)
  const library = compile(abi, sdk)
  if (command === 'prepare') prepare(abi, library, project)
  else build(abi, library, sdk)
}
