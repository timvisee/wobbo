/** Copy text. Returns whether that worked. */
export async function copy(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text)
    return true
  } catch {
    // The clipboard API only exists on HTTPS. Nothing outside of an open dialog
    // can be selected.
    const input = document.createElement('textarea')
    input.value = text
    input.style.cssText = 'position: fixed; opacity: 0'
    ;(document.querySelector('dialog[open]') ?? document.body).append(input)
    input.select()
    const copied = document.execCommand('copy')
    input.remove()
    return copied
  }
}
