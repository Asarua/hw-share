import { readFileSync } from 'node:fs'
import { expect, test } from 'vitest'

const config = new URL('../tauri.windows.conf.json', import.meta.url)
const { nsis } = JSON.parse(readFileSync(config, 'utf8')).bundle.windows
const source = readFileSync(new URL(nsis.installerHooks, config), 'utf8').replaceAll('\r\n', '\n')

function macro(name) {
  return source.split('!macro ' + name + '\n')[1].split('!macroend')[0].trim()
}

test('Explorer registers a per-user file verb with a quoted executable and one path per invocation', () => {
  expect(nsis.installMode).toBe('currentUser')
  const verb = macro('HW_SHARE_SEND_VERB')
  expect(verb).toContain('HW_SHARE_SEND_KEY "Software\\Classes\\*\\shell\\${BUNDLEID}.send"')
  expect(verb).toContain('HW_SHARE_SEND_COMMAND \'"$INSTDIR\\${MAINBINARYNAME}.exe" --send "%1"\'')
  const install = macro('NSIS_HOOK_POSTINSTALL')
  expect(install).toContain('!insertmacro HW_SHARE_SEND_VERB')
  expect(install.match(/WriteReg\w+ .*/g)).toEqual([
    'WriteRegStr HKCU "${HW_SHARE_SEND_KEY}" "" "用 ${PRODUCTNAME} 发送"',
    'WriteRegStr HKCU "${HW_SHARE_SEND_KEY}" "Icon" \'"$INSTDIR\\${MAINBINARYNAME}.exe",0\'',
    'WriteRegStr HKCU "${HW_SHARE_SEND_KEY}" "MultiSelectModel" "Document"',
    'WriteRegStr HKCU "${HW_SHARE_SEND_KEY}\\command" "" \'${HW_SHARE_SEND_COMMAND}\'',
  ])
  expect(install).toContain('!insertmacro UPDATEFILEASSOC')
})

test('the uninstaller removes only the verb still owned by this installation', () => {
  const uninstall = macro('NSIS_HOOK_POSTUNINSTALL')
  expect(uninstall).toContain('!insertmacro HW_SHARE_SEND_VERB')
  expect(uninstall).toContain('ReadRegStr $0 HKCU "${HW_SHARE_SEND_KEY}\\command" ""')
  const owned = uninstall.split('${If} $0 == \'${HW_SHARE_SEND_COMMAND}\'')[1].split('${EndIf}')[0]
  const remove = 'DeleteRegKey HKCU "${HW_SHARE_SEND_KEY}"'
  expect(owned).toContain(remove)
  expect(owned).toContain('!insertmacro UPDATEFILEASSOC')
  expect(source.match(/DeleteReg\w+ .*/g)).toEqual([remove])
})
