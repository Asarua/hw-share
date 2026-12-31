import { expect, it } from 'vitest'
import { napiDeclarations } from '../../scripts/openharmony-types.mjs'

const fn = (name, args, result) => JSON.stringify({
  kind: 'fn', name, js_doc: '', def: 'function ' + name + '(' + args + '): ' + result,
})

it('preserves inferred async and callback signatures across build orders', () => {
  const task = JSON.stringify({ kind: 'impl', name: 'Worker', def: '' })
  const call = fn('call', 'json: string', 'Promise<string>')
  const subscribe = fn('subscribe', 'callback: () => void', 'void')
  const output = napiDeclarations([task, subscribe, call, ''].join('\r\n'))
  expect(output).toBe(napiDeclarations([call, task, subscribe].join('\n')))
  expect(output.split('\n').filter(line => line.startsWith('export'))).toEqual([
    'export function call(json: string): Promise<string>',
    'export function subscribe(callback: () => void): void',
  ])
})

it('fails closed on incomplete or ambiguous N-API metadata', () => {
  const f = fn('start', '', 'void')
  for (const input of [
    '', f + '\n' + f, fn('call', '', 'Promise<unknown>'), fn('read', 'p: any', 'string'),
    '{"name":"foo","kind":"struct","def":"class Foo {}"}', 'not-json',
  ]) expect(() => napiDeclarations(input)).toThrow()
})
