// The light follows the mouse or a finger. Without one, he looks around for a while.
// Nothing is drawn while the light stands still.
{
  const woods = document.getElementById('light'), line = document.getElementById('line'), [flip, torch, pupils, mouth] = ['flip', 'torch', 'pupils', 'mouth'].map((id) => document.getElementById(id))
  const rays = document.querySelectorAll('.ray'), calm = matchMedia('(prefers-reduced-motion: reduce)')
  const THINGS = [[600, 730, 'A sign. It says 404, which doesn’t help.'], [985, 590, 'My house! Click it to go home.'], [1010, 838, 'A list. Not the one you wanted.'], [330, 838, 'So that’s where my sock went.'], [1330, 830, 'A mushroom. Nobody asked for that.'], [1272, 655, 'Someone’s looking back.'], [122, 690, 'There’s another one.']]
  let aim = { x: 985, y: 520 }, at = { x: 985, y: 520 }, side = 1, last = 0, moved = -1e9, found, since = 0, frame = 0, alone = 0, timer
  function place() {
    if (at.x < 740) side = -1
    if (at.x > 792) side = 1
    // The hand, and from there the front of the flashlight.
    const hand = { x: 766 + side * 34 * 1.75, y: 706 + 10 * 1.75 }, turn = Math.atan2(at.y - hand.y, at.x - hand.x), tip = { x: hand.x + Math.cos(turn) * 57, y: hand.y + Math.sin(turn) * 57 }
    const far = Math.hypot(at.x - tip.x, at.y - tip.y), wide = 118, sx = -Math.sin(turn), sy = Math.cos(turn)
    const ring = `M${at.x - wide} ${at.y}a${wide} ${wide} 0 0 0 ${wide * 2} 0a${wide} ${wide} 0 0 0 ${-wide * 2} 0Z`
    const d = far > 40 ? `M${tip.x + sx * 14} ${tip.y + sy * 14}L${at.x + sx * wide} ${at.y + sy * wide}A${wide} ${wide} 0 0 0 ${at.x - sx * wide} ${at.y - sy * wide}L${tip.x - sx * 14} ${tip.y - sy * 14}Z` + ring : ring
    for (const ray of rays) ray.setAttribute('d', d)
    flip.setAttribute('transform', `scale(${side} 1)`)
    torch.setAttribute('transform', `rotate(${(Math.atan2(at.y - hand.y, (at.x - hand.x) * side) * 180) / Math.PI})`)
    const x = at.x - 766, y = at.y - 690, much = 3 / Math.max(60, Math.hypot(x, y))
    pupils.setAttribute('transform', `translate(${x * side * much} ${y * much})`)
  }
  function look(time) {
    const thing = THINGS.find(([x, y]) => Math.hypot(at.x - x, at.y - y) < 75)
    if (thing !== found) found = thing, since = time
    if (found && time - since > 250 && line.textContent !== found[2]) line.textContent = found[2]
    mouth.setAttribute('d', found ? 'M52 78Q60 88 68 78' : 'M50 80q5-5 10-1t10-1')
  }
  function draw(time) {
    frame = 0
    const step = Math.min(0.05, (time - (last || time)) / 1000)
    last = time
    const wander = time - moved > 5000 && !calm.matches && alone < 30
    if (wander) {
      alone += step
      // Within what the screen shows.
      const back = woods.getScreenCTM().inverse(), [left, right] = [0, document.documentElement.clientWidth].map((x) => new DOMPoint(x, 0).matrixTransform(back).x), half = Math.min(620, (right - left) / 2 - 60)
      aim = { x: (left + right) / 2 + Math.sin(time / 2600) * half, y: 660 + Math.sin(time / 1700) * 120 }
    }
    const much = calm.matches ? 1 : 1 - Math.exp(-9 * step)
    at.x += (aim.x - at.x) * much; at.y += (aim.y - at.y) * much
    place(); look(time)
    // Still on its way, or about to say what it found.
    if (wander || Math.hypot(aim.x - at.x, aim.y - at.y) > 0.5 || (found && line.textContent !== found[2])) ask()
    else {
      last = 0
      if (!calm.matches && alone < 30) timer = setTimeout(ask, 5100)
    }
  }
  const ask = () => { clearTimeout(timer); if (!frame) frame = requestAnimationFrame(draw) }
  function point(event) {
    const to = new DOMPoint(event.clientX, event.clientY).matrixTransform(woods.getScreenCTM().inverse())
    aim = { x: to.x, y: to.y }
    moved = performance.now()
    alone = 0
    ask()
  }
  addEventListener('pointermove', point)
  addEventListener('pointerdown', point)
  ask()
}
