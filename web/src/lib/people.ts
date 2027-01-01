import { fold } from './fold'
import type { Member } from './types'

/** From how many people on it helps to search. */
export const MANY = 8
const SHOWN = 50

/** Those that match, but not more than a list can show well. */
export function findPeople(people: Member[], query: string): { shown: Member[]; more: number } {
  const words = fold(query).split(/\s+/).filter(Boolean)
  const found = words.length
    ? people.filter(({ name, email }) => {
        const text = fold(`${name} ${email}`)
        return words.every((word) => text.includes(word))
      })
    : people
  return { shown: found.slice(0, SHOWN), more: Math.max(found.length - SHOWN, 0) }
}
