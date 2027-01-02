// The text field on the start page, with the parser that the app uses. Build it
// with `npm run website` in web/, which writes assets/demo.js.
import { describeRule, formatDate, formatTime, localDate } from '../web/src/lib/dates'
import { parse, type Kind } from '../web/src/lib/quickadd'

const PROJECTS = ['Home', 'Work', 'Groceries', 'Trip to Norway'].map((name) => ({ id: name, name }))
const PEOPLE = ['Robin', 'Sam', 'Alex'].map((name) => ({ id: name, name, email: `${name.toLowerCase()}@example.com` }))
const KINDS: Record<Kind, string> = { wait: 'when', task: 'project', repeat: 'when', date: 'when', time: 'when', priority: 'priority', project: 'project', section: 'project', label: 'label', person: 'person' }

const get = <T extends HTMLElement>(id: string) => document.getElementById(id) as T
const input = get<HTMLInputElement>('demo-input')
const mirror = get('demo-mirror')
const list = get('demo-list')

const read = (text: string) => {
  const now = new Date()
  const time = `${String(now.getHours()).padStart(2, '0')}:${String(now.getMinutes()).padStart(2, '0')}`
  const today = localDate(now)
  return { today, ...parse(text, { today, now: time, projects: PROJECTS, projectId: 'Home', people: () => PEOPLE }) }
}

const element = (tag: string, text: string, className = '') => {
  const made = document.createElement(tag)
  made.textContent = text
  made.className = className
  return made
}

/** Colors what is recognized, on a copy of the text behind the field. */
function draw() {
  const { value } = input
  let from = 0
  mirror.textContent = ''
  for (const { start, end, kind } of read(value).matches) {
    mirror.append(value.slice(from, start), element('mark', value.slice(start, end), KINDS[kind]))
    from = end
  }
  mirror.append(value.slice(from))
  mirror.scrollLeft = input.scrollLeft
}

const rows = () => [...list.children] as HTMLElement[]
const calm = matchMedia('(prefers-reduced-motion: reduce)')

/** What is done goes below the rest, and back to its own place when it isn't. */
function sort() {
  const before = new Map(rows().map((row) => [row, row.offsetTop]))
  const rank = (row: HTMLElement) => (row.classList.contains('done') ? 1e6 : 0) - Number(row.dataset.at)
  const focused = document.activeElement as HTMLElement | null, { scrollTop } = list
  list.append(...rows().sort((a, b) => rank(a) - rank(b)))
  list.scrollTop = scrollTop
  // Moving it takes the focus away.
  if (focused !== document.activeElement) focused?.focus({ preventScroll: true })
  if (calm.matches) return
  for (const [row, top] of before) {
    const far = top - row.offsetTop
    if (far) row.animate([{ transform: `translateY(${far}px)` }, { transform: 'none' }], { duration: 350, easing: 'cubic-bezier(0.3, 0, 0.2, 1)' })
  }
}

let count = 0
function add(text: string, fresh = false) {
  const task = read(text)
  if (!task.content) return
  const row = element('li', '', fresh ? 'fresh' : '')
  const check = element('button', '', `check p${task.priority ?? 4}`) as HTMLButtonElement
  check.type = 'button'
  check.setAttribute('aria-label', `Complete ${task.content}`)
  check.setAttribute('aria-pressed', 'false')
  check.onclick = () => {
    row.classList.remove('fresh')
    check.setAttribute('aria-pressed', String(row.classList.toggle('done')))
    sort()
  }
  const details = element('small', '')
  const say = (text: string | false | undefined, className = '') => text && details.append(element('span', text, className))
  say(task.wait_until && `Hidden until ${formatDate(task.wait_until, task.today)}`, 'when')
  say(task.due_date && formatDate(task.due_date, task.today) + (task.due_time ? ` ${formatTime(task.due_time)}` : ''), 'when')
  say(task.recurrence && describeRule(task.recurrence))
  for (const label of task.labels) say(`@${label}`)
  say(task.assignee_id && `for ${task.assignee_id}`)
  say(task.project_id ?? 'Inbox')
  const text_ = element('div', '')
  text_.append(element('b', task.content), details)
  row.append(check, text_)
  row.dataset.at = String(++count)
  list.prepend(row)
  list.scrollTop = 0
}

add('Book the ferry next friday #Trip to Norway p2')
add('Take out the bins today 19:30 #Home @quick')
for (const example of document.querySelectorAll<HTMLButtonElement>('#demo-examples button')) {
  example.onclick = () => {
    input.value = example.textContent!
    input.focus()
    draw()
  }
}
for (const event of ['input', 'scroll', 'keyup', 'focus', 'blur']) input.addEventListener(event, draw)
get<HTMLFormElement>('demo').onsubmit = (event) => {
  event.preventDefault()
  add(input.value, true)
  input.value = ''
  draw()
  input.focus()
}
get('demo-box').hidden = false
draw()
document.fonts.ready.then(draw)
