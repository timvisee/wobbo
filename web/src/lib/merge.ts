// Takes over newly loaded data, leaving everything that stayed the same alone.
// With thousands of tasks, showing all of it again takes a while.

type Item = Record<string, unknown>

/** Whether two values are the same, given what JSON can hold. */
export function same(a: unknown, b: unknown): boolean {
  if (a === b) return true
  if (typeof a !== 'object' || typeof b !== 'object' || !a || !b || Array.isArray(a) !== Array.isArray(b)) return false
  const keys = Object.keys(a)
  return keys.length === Object.keys(b).length && keys.every((key) => key in b && same((a as Item)[key], (b as Item)[key]))
}

/**
 * A copy of data that came from JSON. Takes a fraction of the time that `$state.snapshot` does, and even less
 * when most of it is still like an earlier copy, `known`. It uses those parts again.
 */
export function plain<T>(value: T, known?: unknown): T {
  if (typeof value !== 'object' || !value) return value
  const before = typeof known === 'object' && known && Array.isArray(known) === Array.isArray(value) ? (known as Item) : undefined
  // Every way to look at the state takes time, so not `Object.keys`, which looks at each key too.
  const keys = Array.isArray(value) ? undefined : (Reflect.ownKeys(value) as string[])
  const size = keys ? keys.length : (value as unknown[]).length
  const values = new Array<unknown>(size)
  let changed = !before || size !== (keys ? Object.keys(before) : (before as unknown as unknown[])).length
  for (let i = 0; i < size; i++) {
    const key = keys ? keys[i] : i
    const earlier = before?.[key]
    values[i] = plain((value as Item)[key], earlier)
    if (values[i] !== earlier || (earlier === undefined && before && !(key in before))) changed = true
  }
  if (!changed) return known as T
  if (!keys) return values as T
  const copy: Item = {}
  for (let i = 0; i < size; i++) copy[keys[i]] = values[i]
  return copy as T
}

/**
 * Put `next` in `target[name]`. What is there now is also given as plain data,
 * as comparing that is a lot faster.
 */
function mergeList(target: Record<string, unknown>, name: string, plain: Item[], next: Item[], key: string) {
  const current = target[name] as Item[]
  const known = new Map(plain.map((item, i) => [item[key], i]))
  let moved = plain.length !== next.length
  const merged = next.map((item, i) => {
    const at = known.get(item[key])
    if (at !== i) moved = true
    if (at === undefined) return item
    if (same(plain[at], item)) return current[at]
    if (Object.keys(plain[at]).some((key) => !(key in item))) {
      moved = true
      return item
    }
    for (const [key, value] of Object.entries(item)) if (!same(plain[at][key], value)) current[at][key] = value
    return current[at]
  })
  if (moved) target[name] = merged
}

/** `plain` is what `target` holds, without anything around it. */
export function merge(target: object, plain: object, next: object) {
  const to = target as Item, from = plain as Item
  for (const [name, value] of Object.entries(next)) {
    const before = from[name]
    if (same(before, value)) continue
    const key = name === 'labels' ? 'name' : 'id'
    const list = (value: unknown): value is Item[] => Array.isArray(value) && value.every((item) => typeof item === 'object' && item && key in item)
    if (list(before) && list(value) && before.length && before.length === (to[name] as Item[]).length) mergeList(to, name, before, value, key)
    else to[name] = value
  }
}
