// The parts of the start page to play with. The picture that the cards replace stays for people without JavaScript.
{
  const make = (tag, name = '', text = '') => { const made = document.createElement(tag); made.className = name; made.textContent = text; return made }
  const get = (id) => document.getElementById(id)
  const wait = (ms) => new Promise((done) => setTimeout(done, ms))
  const calm = matchMedia('(prefers-reduced-motion: reduce)')

  // Plan my day: right is today, left is tomorrow.
  {
    const TASKS = [['Home', 'Replace the light above the stove', 'It’s been waiting for 2 days'], ['Trip to Norway', 'Renew passport', 'The trip is in 5 weeks'], ['Inbox', 'Call the dentist', 'About 5 minutes'], ['Home', 'Clean the oven', 'Last done 13 days ago'], ['Reading list', 'Finish that very long book', 'Moved 9 times already']]
    const plan = make('div', 'plan'), pile = make('div', 'pile'), foot = make('div'), choices = make('div', 'choices'), tally = make('div', 'tally')
    let cards = [], picked, busy = false
    tally.setAttribute('aria-live', 'polite')
    const stack = () => cards.forEach((card, i) => {
      card.style.transform = `translateY(${Math.min(i, 3) * 12}px) scale(${1 - Math.min(i, 3) * 0.045})`
      card.style.zIndex = 9 - i
      card.style.opacity = i > 2 ? 0 : 1
      card.inert = i > 0
    })
    const count = () => {
      tally.textContent = ''
      for (let i = 0; i < Math.max(3, picked.today); i++) tally.append(make('u', i < picked.today ? (i > 2 ? 'over' : 'on') : ''))
      tally.append(make('span', '', picked.today > 3 ? 'That’s getting full' : `${picked.today} for today`))
    }
    async function choose(what) {
      const card = cards[0]
      if (!card || busy) return
      busy = true
      picked[what]++
      card.classList.remove('held')
      for (const [mark, name] of [[card.children[3], 'today'], [card.children[4], 'tomorrow']]) mark.style.opacity = what === name ? 1 : 0
      card.style.transform = { today: 'translate(130%, 20px) rotate(16deg)', tomorrow: 'translate(-130%, 20px) rotate(-16deg)', gone: 'translateY(70px) scale(0.5)' }[what]
      card.style.opacity = 0
      cards.shift()
      stack()
      count()
      await wait(calm.matches ? 0 : 260)
      card.remove()
      busy = false
      if (!cards.length) end()
    }
    function end() {
      const box = make('div', 'end'), face = make('img', 'wobble'), full = picked.today > 3, none = !picked.today
      face.src = `assets/wobbo-${full ? 'puzzled' : none ? 'calm' : 'happy'}.svg`
      face.alt = ''
      box.append(face, make('b', '', full ? `${picked.today} is a lot for one day` : none ? 'A day off. Enjoy it!' : 'That’s a day you can do'), make('span', '', `${picked.tomorrow} for tomorrow, ${picked.gone} let go. ${full ? 'Shall we go through it again?' : 'I’ll remember the rest.'}`))
      pile.append(box)
      choices.replaceChildren(button('Again', start))
    }
    const button = (text, act) => { const made = make('button', '', text); made.type = 'button'; made.onclick = act; return made }
    function start() {
      picked = { today: 0, tomorrow: 0, gone: 0 }
      pile.replaceChildren()
      cards = TASKS.map(([project, name, hint]) => {
        const card = make('div', 'card')
        card.append(make('small', '', project), make('b', '', name), make('span', '', hint), make('i', '', 'Today'), make('i', '', 'Tomorrow'))
        card.onpointerdown = (event) => {
          if (card !== cards[0] || busy || event.button) return
          const from = event.clientX
          let far = 0
          card.setPointerCapture(event.pointerId)
          card.classList.add('held')
          card.onpointermove = ({ clientX }) => {
            far = clientX - from
            card.style.transform = `translate(${far}px, ${Math.abs(far) * 0.06}px) rotate(${far * 0.05}deg)`
            card.children[3].style.opacity = Math.min(1, Math.max(0, far / 90))
            card.children[4].style.opacity = Math.min(1, Math.max(0, -far / 90))
          }
          const drop = (chosen) => {
            card.onpointermove = card.onpointerup = card.onpointercancel = null
            card.classList.remove('held')
            if (chosen && Math.abs(far) > 80) return choose(far > 0 ? 'today' : 'tomorrow')
            for (const mark of [card.children[3], card.children[4]]) mark.style.opacity = 0
            stack()
          }
          card.onpointerup = () => drop(true)
          card.onpointercancel = () => drop(false)
        }
        return card
      })
      pile.append(...cards)
      choices.replaceChildren(button('Today', () => choose('today')), button('Tomorrow', () => choose('tomorrow')), button('Let it go', () => choose('gone')))
      stack()
      count()
    }
    foot.append(choices)
    plan.append(tally, pile, foot)
    plan.style.gridTemplateRows = 'auto 1fr auto'
    start()
    get('plan').replaceChildren(plan)
  }

  // Someone is trying to sleep.
  {
    const sleeper = get('sleeper'), bubble = get('bubble'), LINES = ['Five more minutes…', 'Is it tomorrow already?', 'I didn’t forget anything.', 'Fine. I’m awake. Hi!']
    let times = 0, timer
    sleeper.addEventListener('click', () => {
      const line = times++ % LINES.length
      get('mumble').textContent = LINES[line]
      sleeper.classList.remove('awake', 'wide-awake')
      sleeper.getBoundingClientRect()
      sleeper.classList.add('awake')
      sleeper.classList.toggle('wide-awake', line === 3)
      bubble.classList.add('on')
      clearTimeout(timer)
      timer = setTimeout(() => { sleeper.classList.remove('awake', 'wide-awake'); bubble.classList.remove('on') }, 2600)
    })
  }
}
