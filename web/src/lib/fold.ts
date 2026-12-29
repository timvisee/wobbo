/** Text to compare with, so that “cafe” finds “Café”. */
export const fold = (text: string) => text.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase()

/** Whether every word is the start of one in the text. Both have to be folded. */
export const startsWords = (text: string, words: string[]) => {
  const plain = ` ${text} ${text.replace(/[^\p{L}\p{N}]+/gu, ' ')}`
  return words.every((word) => plain.includes(` ${word}`))
}
