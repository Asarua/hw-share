// Bundle the same legal files in the Windows portable ZIP and OpenHarmony HAP
// as Tauri includes in its native installers. Exclude unrelated resources.
import { lstatSync, readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

const config = JSON.parse(readFileSync(new URL('../src-tauri/tauri.conf.json', import.meta.url), 'utf8'))
export const notices = []
export const noticeFiles = []
for (const [source, name] of Object.entries(config.bundle.resources)) {
  if (!/^(?:LICENSE[A-Za-z0-9_.-]*\/?|[A-Z_]+_NOTICES\.md)$/.test(name)) continue
  if (source !== '../' + name) throw new Error('Unexpected license path ' + source)
  notices.push(name.replace(/\/$/, ''))
  if (!name.endsWith('/')) {
    noticeFiles.push(name)
    continue
  }
  const dir = fileURLToPath(new URL(source, import.meta.url))
  for (const file of readdirSync(dir, { recursive: true })) {
    if (lstatSync(join(dir, file)).isFile()) noticeFiles.push(name + file.replaceAll('\\', '/'))
  }
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const [mode, directory] = process.argv.slice(2)
  if (mode === '--verify') {
    if (!directory || !noticeFiles.length) throw new Error('Missing resource directory or notice list')
    const root = fileURLToPath(new URL('../', import.meta.url))
    for (const name of noticeFiles) {
      const packaged = join(directory, name)
      if (!lstatSync(packaged).isFile() || !readFileSync(packaged).equals(readFileSync(join(root, name)))) {
        throw new Error('Unexpected license content: ' + packaged)
      }
    }
  } else {
    console.log(JSON.stringify(mode === '--files' ? noticeFiles : notices))
  }
}
