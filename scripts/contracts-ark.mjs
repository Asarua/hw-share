import assert from 'node:assert/strict'

const upper = s => s[0].toUpperCase() + s.slice(1)
const base = 'src-openharmony/entry/src/main/ets/platform/'

// ArkTS uses named interfaces and enums. Keep the exact union checks at the
// untrusted page boundary, separate from WebBridge's explicit permission list.
export function arkBindings({ models, native, fields, type, dispatch, quote, emit, bridgeNames, limits }) {
  function enumeration(name, values) {
    const members = values.map(s => `  ${upper(s)} = ${quote(s)}`)
    return `export enum ${name} {\n${members.join(',\n')}\n}`
  }

  function structure(name, schema) {
    const props = fields(schema).map(f => `  ${f.name}: ${type(f.value)}`)
    return `export interface ${name} {\n${props.join('\n')}\n}`
  }

  function variants(schema, tag) {
    return schema.oneOf.map(s => {
      const values = s.properties[tag].enum
      assert.equal(values.length, 1)
      return values[0]
    })
  }

  function request(name, schema, tag, kind, validate) {
    const values = variants(schema, tag)
    const props = new Map([[tag, kind]])
    for (const variant of schema.oneOf) {
      assert.equal(variant.additionalProperties, false)
      for (const field of fields(variant)) {
        if (field.name === tag) continue
        const text = type(field.value)
        if (props.has(field.name)) assert.equal(props.get(field.name), text)
        props.set(field.name, text)
      }
    }
    const members = Array.from(props, ([key, value]) => {
      const optional = schema.oneOf.every(s => s.required.includes(key)) ? '' : '?'
      return `  ${key}${optional}: ${value}`
    })
    const result = [
      enumeration(kind, values),
      `export interface ${name} {\n${members.join('\n')}\n}`,
    ]
    if (validate) result.push(`export function is${name}(value: ${name}${name === 'Action' ? ' | undefined' : ''}): boolean {
  if (!value || typeof value !== 'object' || Array.isArray(value)) return false
${dispatch(schema, tag, s => kind + '.' + upper(s))}
}`)
    return result
  }

  // Only the envelope is handled here. The web client checks the method-specific
  // payload before React sees it. ArkTS never has to replicate the snapshot model.
  assert.deepEqual(native.NativeRequest.definitions.Action, models.Action)
  assert.deepEqual(native.NativeReply.definitions.IpcError, models.IpcError)
  assert.deepEqual(native.NativeReply.definitions.ErrorCode, models.ErrorCode)
  for (const event of models.Change.oneOf) {
    assert.deepEqual(event.required, ['data', 'type'])
  }
  const reply = new Map()
  for (const schema of [models.WebReply, native.NativeReply]) {
    for (const variant of schema.anyOf) {
      for (const { name, value } of fields(variant)) {
        const t = name === 'data' ? 'Object' : type(value)
        if (reply.has(name)) assert.equal(reply.get(name), t)
        reply.set(name, t)
      }
    }
  }
  emit(base + 'Action.ets', [
    bridgeNames,
    'export const MAX_PICK_FILES = ' + limits.ohPickFiles,
    ...request('Action', models.Action, 'op', 'Op', true),
    ...request('Message', models.Message, 'method', 'Method', true),
    enumeration('ErrorCode', models.ErrorCode.enum),
    structure('IpcError', models.IpcError),
    enumeration('ChangeType', variants(models.Change, 'type')),
    'export interface Change {\n  type: ChangeType\n  data: Object\n}',
    'export interface Reply {\n' + Array.from(reply, ([k, t]) => `  ${k}?: ${t}`).join('\n') + '\n}',
    `export function failure(code: ErrorCode, message: string): Reply {
  const error: IpcError = { code: code, message: message }
  return { error: error }
}`,
  ])

  const { NativeRequest } = native
  const functions = NativeRequest.oneOf.map(variant => {
    const op = variant.properties.op.enum[0]
    const name = ({ import: 'importFiles', export: 'exportFile' })[op] ?? op
    const args = fields(variant).filter(f => f.name !== 'op')
      .sort((a, b) => Number(b.name === 'id') - Number(a.name === 'id'))
    const params = args.map(f => f.name + ': ' + type(f.value))
    const props = ['op: NativeOp.' + upper(op), ...args.map(f => f.name + ': ' + f.name)]
    return `export function ${name}(${params.join(', ')}): Promise<Reply> {
  return call({ ${props.join(', ')} })
}`
  })
  emit(base + 'Native.ets', [
    "import native from 'libhwshare.so'\nimport { Action, Reply } from './Action'",
    structure('PickedFile', NativeRequest.definitions.PickedFile),
    ...request('NativeRequest', NativeRequest, 'op', 'NativeOp', false),
    `async function call(request: NativeRequest): Promise<Reply> {
  const response: string = await native.call(JSON.stringify(request))
  return JSON.parse(response) as Reply
}`,
    ...functions,
  ])
}
