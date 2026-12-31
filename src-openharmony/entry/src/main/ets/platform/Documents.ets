import { fileIo as fs, picker } from '@kit.CoreFileKit'
import { Action, ErrorCode, MAX_PICK_FILES, Op, Reply, failure } from './Action'
import { PickedFile, cancelExport, exportFile, exportName, importFiles, request } from './Native'
import { session } from './Session'

function snapshot(): Promise<Reply> {
  return request({ op: Op.Snapshot })
}

function closeFile(file: fs.File): void {
  try {
    fs.closeSync(file)
  } catch {
    // Continue closing other grants even when one provider has revoked access.
  }
}

function systemPicker(): picker.DocumentViewPicker {
  if (!session.context || !session.active) throw new Error('Window unavailable')
  return new picker.DocumentViewPicker(session.context)
}

async function pick(valid: () => boolean): Promise<Reply> {
  const options = new picker.DocumentSelectOptions()
  // The default file picker also works without the optional FolderSelection capability.
  options.maxSelectNumber = MAX_PICK_FILES
  const uris = await systemPicker().select(options)
  await session.afterPicker()
  if (!valid()) throw new Error('Expired picker')
  if (!uris.length) return snapshot()
  if (uris.length > options.maxSelectNumber) throw new Error('Selection too large')

  const handles: fs.File[] = []
  const grants: PickedFile[] = []
  try {
    for (const uri of uris) {
      const file = await fs.open(uri, fs.OpenMode.READ_ONLY)
      handles.push(file)
      if (!valid()) throw new Error('Expired picker')
      grants.push({ fd: file.fd, name: file.name })
    }
    // Never return a URI, fd or private path to the webview.
    // The descriptor must stay open until Rust has copied it into the cache.
    return await importFiles(grants)
  } finally {
    handles.forEach(closeFile)
  }
}

async function save(id: string, valid: () => boolean): Promise<Reply> {
  let output: fs.File | undefined
  try {
    // Rust holds the checked source until export or cancellation, even if
    // another file arrives and refreshes the page's inbox while we wait.
    const result = await exportName(id)
    if (result.error) return result
    if (!valid() || typeof result.data !== 'string') throw new Error('Invalid item')
    const options = new picker.DocumentSaveOptions()
    options.newFileNames = [result.data]
    const uris = await systemPicker().save(options)
    await session.afterPicker()
    if (!valid()) throw new Error('Expired picker')
    if (!uris.length) return cancelExport(id)
    // Rust rechecks the source and destination before truncating the output.
    output = await fs.open(uris[0], fs.OpenMode.WRITE_ONLY)
    if (!valid()) throw new Error('Expired picker')
    return await exportFile(id, output.fd)
  } catch {
    await cancelExport(id)
    throw new Error('Save failed')
  } finally {
    if (output) closeFile(output)
  }
}

let picking = false

export async function choose(action: Action, valid: () => boolean): Promise<Reply> {
  if (picking) return failure(ErrorCode.Busy, '请先完成当前的文件选择。')
  picking = true
  try {
    if (action.op === Op.Pick) return await pick(valid)
    if (action.op === Op.Export && typeof action.id === 'string') return await save(action.id, valid)
    return failure(ErrorCode.InvalidRequest, '收件箱文件标识无效。')
  } catch {
    return failure(ErrorCode.OperationFailed, '无法访问所选文件，请检查权限和剩余空间。')
  } finally {
    picking = false
  }
}
