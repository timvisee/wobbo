/** The tasks in a list that was copied from elsewhere, without bullets, numbers and checkboxes. */
export const linesOf = (text: string) =>
  text
    .split('\n')
    .map((line) => line.replace(/^\s*(?:(?:[-*•]|\d+[.)])\s+)?(?:\[[ x]?\]\s+)?/i, '').trim())
    .filter(Boolean)
