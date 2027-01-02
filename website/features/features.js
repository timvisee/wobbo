// Finds features while you type, also when you ask it as a question.
{
  const form = document.querySelector('.ask'), field = form.querySelector('input'), said = form.querySelector('output'), cross = form.querySelector('button')
  const sections = [...document.querySelectorAll('.list section')], none = document.querySelector('.none')
  const plain = (text) => text.toLowerCase().normalize('NFD').replace(/[\u0300-\u036f]/g, '').replace(/[’']/g, '')
  const SMALL = new Set('a an the i me my you your it is are be can could do does have has with for to of in on and or there how wobbo use get'.split(' '))
  const items = sections.flatMap((section) => [...section.querySelectorAll('li')].map((li) => ({ li, text: plain(`${section.querySelector('h2').textContent} ${li.textContent} ${li.dataset.words}`) })))

  const find = () => {
    cross.hidden = !field.value
    const typed = plain(field.value).split(/[^\p{L}\p{N}&#~-]+/u).filter(Boolean), some = typed.filter((word) => !SMALL.has(word))
    // "Calendars" also finds "calendar".
    const words = (some.length ? some : typed).map((word) => (word.length > 3 ? word.replace(/s$/, '') : word))
    let found = 0
    for (const { li, text } of items) found += !(li.hidden = !words.every((word) => text.includes(word)))
    for (const section of sections) section.hidden = !section.querySelector('li:not([hidden])')
    none.hidden = found > 0
    document.documentElement.classList.toggle('asking', words.length > 0)
    said.textContent = words.length ? `${found} found` : ''
    const top = document.querySelector('.all').getBoundingClientRect().top
    if (words.length && top < 0) scrollBy({ top: top - 90, behavior: 'instant' })
  }
  const clear = () => { field.value = ''; find() }
  form.hidden = false
  cross.addEventListener('click', () => { clear(); field.focus() })
  field.addEventListener('input', find)
  form.addEventListener('submit', (event) => { event.preventDefault(); field.blur() })
  addEventListener('keydown', (event) => {
    if (event.key === '/' && event.target !== field && !event.ctrlKey && !event.metaKey) { event.preventDefault(); field.focus() }
    if (event.key === 'Escape' && event.target === field) clear()
  })
  // What a link goes to may be hidden.
  document.querySelector('.all > nav').addEventListener('click', () => { if (field.value) clear() })
  // Coming back to the page, browsers fill in what was typed.
  if (field.value) find()

  const links = new Map([...document.querySelectorAll('.all > nav a')].map((link) => [link.hash.slice(1), link]))
  const watcher = new IntersectionObserver((seen) => {
    for (const { target, isIntersecting } of seen) links.get(target.id)?.classList.toggle('here', isIntersecting)
  }, { rootMargin: '-25% 0px -74% 0px' })
  for (const section of sections) watcher.observe(section)
}
