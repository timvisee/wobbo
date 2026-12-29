export type Kind = 'added' | 'completed' | 'changed'
export const KINDS: Record<Kind, string> = { completed: 'Completed tasks', added: 'Added tasks', changed: 'Other changes' }
export const DEFAULT_KIND = 'all'
