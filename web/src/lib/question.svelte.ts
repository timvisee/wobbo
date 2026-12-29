// Asks before doing something that is hard to take back. AskDialog shows it.

export interface Question {
  /** A short question that names what it is about. */
  title: string
  /** What happens. */
  text: string
  /** What the button does, such as “Delete project”. */
  button: string
  /** For what can't be undone easily. The keyboard starts on Cancel then. */
  danger?: boolean
}

export const question = $state({ asked: undefined as Question | undefined })
let answer: ((yes: boolean) => void) | undefined

/**
 * Resolves to whether to go on. Time passes until then, in which others can
 * change things. So look again whether what it is about still exists.
 */
export function askFirst(asked: Question): Promise<boolean> {
  reply(false)
  question.asked = asked
  return new Promise((resolve) => (answer = resolve))
}

export function reply(yes: boolean) {
  const [resolve, asked] = [answer, question.asked]
  answer = undefined
  resolve?.(yes)
  // What it was for happens first. The focus then goes to something that is still there.
  setTimeout(() => { if (question.asked === asked) question.asked = undefined })
}

/** A name in quotes, that fits in a title. */
export const quoted = (name: string) => `“${name.length > 60 ? `${name.slice(0, 60).trimEnd()}…` : name}”`
