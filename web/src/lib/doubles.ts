// Merging a project into the same one of someone else. The Android app says the same.

/** What merging does, by number of tasks. */
export interface Merged {
  /** Only in the project of the user, so these move. */
  moved: number
  same: number
  /** Not in the other anymore, so these stay in the archive. */
  left: number
  comments: number
}

const count = (number: number, what: string) => `${number} ${what}${number === 1 ? '' : 's'}`

/** What someone should know before they do it. */
export function describeMerge({ moved, same, left, comments }: Merged, owner: string): string {
  const parts = [moved && count(moved, 'task'), comments && count(comments, 'comment')].filter((part) => !!part)
  const text = []
  if (parts.length) text.push(`${parts.join(' and ')} that ${moved + comments === 1 ? 'is' : 'are'} only in yours will move there, where everyone in it can see ${moved + comments === 1 ? 'it' : 'them'}.`)
  if (same) text.push(`${count(same, 'task')} ${same === 1 ? 'is' : 'are'} in both. Where these differ, the one of ${owner} stays.`)
  if (left) text.push(`${count(left, 'task')} ${left === 1 ? 'isn’t' : 'aren’t'} in the other anymore and ${left === 1 ? 'stays' : 'stay'} in yours.`)
  text.push('Your project then goes to the archive, so nothing is lost.')
  return text.join(' ')
}
