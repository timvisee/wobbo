interface Item { id: string; parent_id: string | null; completed_at: number | null }

/**
 * What to complete again to take back that a task was reopened, in this order.
 * Its parents were reopened too. Completing one also completes what is below it, so
 * those that were completed together are only in here once.
 */
export function toRestore<T extends Item>(task: T, find: (id: string) => T | undefined): T[] {
  const chain = [task]
  for (let up = task.parent_id; up; up = chain.at(-1)!.parent_id) {
    const parent = find(up)
    if (!parent?.completed_at) break
    chain.push(parent)
  }
  return chain.filter(({ completed_at }, i) => chain[i + 1]?.completed_at !== completed_at).map((item) => ({ ...item }))
}
