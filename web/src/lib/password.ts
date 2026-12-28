// What makes a password too weak. Kept in sync with `src/password.rs`, they are
// tested with the same examples in `tests/passwords.json`.

export const MIN_LENGTH = 8

export type Problem = 'short' | 'long' | 'common' | 'personal'

const COMMON = new Set([
  'password', 'passwort', 'wachtwoord', 'welcome', 'welkom', 'letmein', 'iloveyou', 'admin',
  'administrator', 'changeme', 'secret', 'sunshine', 'princess', 'football', 'baseball',
  'superman', 'batman', 'monkey', 'dragon', 'master', 'shadow', 'trustno', 'whatever',
  'starwars', 'login', 'test', 'testtest', 'user', 'guest', 'default', 'wobbo', 'qwerty',
  'azerty', 'qwertz',
])
const SEQUENCES = ['01234567890', 'abcdefghijklmnopqrstuvwxyz', 'qwertyuiopasdfghjklzxcvbnm']
const LOOKALIKES: Record<string, string> = { 0: 'o', 1: 'i', '!': 'i', 3: 'e', 4: 'a', '@': 'a', 5: 's', $: 's' }

/** `personal` is the name and email address of the user, as far as known. */
export function passwordProblem(input: string, personal: string[] = []): Problem | null {
  const password = input.toLowerCase()
  const characters = [...password]
  if (characters.length < MIN_LENGTH) return 'short'
  if (characters.length > 256) return 'long'

  const reversed = [...characters].reverse().join('')
  const sequence = SEQUENCES.some((sequence) => sequence.includes(password) || sequence.includes(reversed))
  // Dates and phone numbers.
  const number = characters.length < 12 && /^[0-9]+$/.test(password)
  const word = password
    .replace(/^\P{Alphabetic}+|\P{Alphabetic}+$/gu, '')
    .replace(/[01!34@5$]/g, (character) => LOOKALIKES[character])
  if (new Set(characters).size < 4 || sequence || number || COMMON.has(word)) return 'common'

  let rest = password
  for (const text of personal) {
    // Without the domain, which says little about the user.
    for (const part of text.split('@')[0].toLowerCase().split(/[^\p{Alphabetic}\p{N}]+/u)) {
      if ([...part].length >= 3) rest = rest.replaceAll(part, '')
    }
  }
  const left = rest.match(/[\p{Alphabetic}\p{N}]/gu)?.length ?? 0
  return rest !== password && left < 6 ? 'personal' : null
}
