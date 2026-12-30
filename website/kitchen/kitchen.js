// Shows how chores take turns: check one off on the phone, and it moves to the
// next person on the wall.
{
  const people = [['Robin', '#00806f'], ['Sam', '#7a55c7'], ['Alex', '#b85300']]
  const chores = [['Take out the bins', 0], ['Water the plants', 1], ['Vacuum downstairs', 2]].map(([name, who]) => ({ name, who }))
  const get = (id) => document.getElementById(id)
  const make = (tag, text = '', className = '') => Object.assign(document.createElement(tag), { textContent: text, className })
  const badge = (who) => {
    const made = make('span', people[who][0][0], 'who')
    made.style.setProperty('--who', people[who][1])
    return made
  }

  function draw(moved) {
    get('people').replaceChildren(...people.map(([name, color], who) => {
      const card = make('div')
      card.style.setProperty('--who', color)
      const title = make('h3')
      title.append(badge(who), name)
      const list = make('ul')
      list.append(...chores.filter((chore) => chore.who === who).map((chore) => make('li', chore.name, chore === moved ? 'fresh' : '')))
      card.append(title, list.children.length ? list : make('em', 'Nothing today'))
      return card
    }))
    get('chores').replaceChildren(...chores.map((chore) => {
      const button = make('button', chore.name)
      button.type = 'button'
      button.setAttribute('aria-label', `${chore.name}, turn of ${people[chore.who][0]}. Check off`)
      button.append(badge(chore.who))
      button.onclick = () => {
        button.classList.add('busy')
        setTimeout(() => {
          chore.who = (chore.who + 1) % people.length
          draw(chore)
          get('chores').children[chores.indexOf(chore)].focus({ preventScroll: true })
        }, 260)
      }
      return button
    }))
  }

  const tick = () => {
    const now = new Date()
    get('time').textContent = now.toLocaleTimeString('en-US', { hour: 'numeric', minute: '2-digit' }).replace(/\s?[AP]M/, '')
    get('weekday').textContent = now.toLocaleDateString('en-US', { weekday: 'long' })
    for (const more of [1, 2]) {
      const day = new Date(now.getFullYear(), now.getMonth(), now.getDate() + more)
      get(`day${more}`).textContent = more === 1 ? 'Tomorrow' : day.toLocaleDateString('en-US', { weekday: 'long' })
    }
    get('date').textContent = now.toLocaleDateString('en-US', { month: 'long', day: 'numeric' })
  }
  draw()
  tick()
  setInterval(tick, 5000)
  get('hand').hidden = false
}
