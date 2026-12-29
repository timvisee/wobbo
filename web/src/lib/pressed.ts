// Whether a mouse button or finger is down. Things shouldn't move away from under
// it, as the click is lost then.
let pressed = false
for (const name of ['pointerup', 'pointercancel']) addEventListener(name, () => (pressed = false), true)
addEventListener('pointerdown', () => (pressed = true), true)
// Of the window itself, so not of what has focus in it.
addEventListener('blur', () => (pressed = false))

export const isPressed = () => pressed
