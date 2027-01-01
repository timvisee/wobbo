// Where text is on screen in a field, which browsers don't tell.

const COPIED = ['font', 'letterSpacing', 'wordSpacing', 'textIndent', 'padding', 'borderWidth', 'borderStyle', 'boxSizing', 'tabSize'] as const

/** The place of a character from the corner of a field, without scrolling. */
export function placeOf(field: HTMLTextAreaElement, at: number): { top: number; left: number; height: number } {
  const copy = document.createElement('div')
  const style = getComputedStyle(field)
  for (const name of COPIED) copy.style[name] = style[name]
  Object.assign(copy.style, { position: 'absolute', visibility: 'hidden', whiteSpace: 'pre-wrap', overflowWrap: 'break-word', lineHeight: style.lineHeight, width: `${field.offsetWidth}px` })
  const rest = document.createElement('span')
  // With what follows, as a word moves to the next line as a whole.
  rest.textContent = field.value.slice(at) || '.'
  copy.append(field.value.slice(0, at), rest)
  document.body.append(copy)
  const first = rest.getClientRects()[0]
  const { top, left } = copy.getBoundingClientRect()
  copy.remove()
  return { top: first.top - top, left: first.left - left, height: first.height }
}

/** Whether there is no line above the cursor, also where a long one wraps. */
export const onFirstLine = (field: HTMLTextAreaElement) =>
  field.selectionStart === field.selectionEnd && placeOf(field, field.selectionStart).top < placeOf(field, 0).top + 2
