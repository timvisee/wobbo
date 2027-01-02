import { expect, test, vi } from 'vitest'
import { EXAMPLES, describe, describeDay, expand, firstDay, fit, snapshot, suggestDay, type TemplateData } from './templates'
import type { Task } from './types'

const task = (id: string, input: Partial<Task> = {}): Task => ({
  id, content: id, description: '', priority: 4, project_id: 'p', section_id: null, parent_id: null, due_date: null, due_time: null, recurrence: null,
  assignee_id: null, created_by: null, position: 0, completed_at: null, created_at: 0, labels: [], turns: [], last_done_at: null, guest_name: null, wait_until: null, waits_for: null, comment_count: 0, ...input,
})
const base = { kind: 'project', color: 'blue', layout: 'board', sections: [{ id: 's1', name: 'One' }, { id: 's2', name: 'Two' }] } as const
vi.stubGlobal('location', { origin: 'https://todo.example.com' })
let n = 0
const newId = () => `new${++n}`

test('takes a snapshot with subtasks after their parent', () => {
  const tasks = [
    task('child', { parent_id: 'top', section_id: 's2', position: 1 }),
    task('last', { position: 9, due_date: '2027-01-10', due_time: '09:00', recurrence: 'FREQ=DAILY' }),
    task('top', { section_id: 's2', position: 3, due_date: '2027-01-07', priority: 1, labels: ['a'], description: 'Hi' }),
    task('orphan', { parent_id: 'gone', position: 2 }),
  ]
  expect(snapshot({ ...base, sections: [...base.sections], tasks }, '2027-01-10')).toEqual({
    version: 1, kind: 'project', color: 'blue', layout: 'board', sections: ['One', 'Two'],
    tasks: [
      { content: 'orphan' },
      { content: 'top', section: 1, day: -3, priority: 1, labels: ['a'], description: 'Hi' },
      { content: 'child', parent: 1 },
      { content: 'last', day: 0, due_time: '09:00', recurrence: 'FREQ=DAILY' },
    ],
  })
})

test('suggests the day that dates count from', () => {
  const dated = [task('a', { due_date: '2027-01-03' }), task('b', { due_date: '2027-01-09' }), task('c', { due_date: '2027-02-01', recurrence: 'FREQ=DAILY' })]
  expect(suggestDay(dated, 'project')).toBe('2027-01-09')
  expect(suggestDay(dated, 'task')).toBe('2027-01-03')
  expect(suggestDay([dated[2]], 'project')).toBe('2027-02-01')
  expect(suggestDay([task('a')], 'project')).toBe(null)
})

test('comes back the same, on another day', () => {
  const data: TemplateData = {
    version: 1, kind: 'project', color: 'blue', layout: 'list', sections: ['One'],
    tasks: [{ content: 'a', section: 0, day: -3, due_time: '10:00', assignee_id: 'me' }, { content: 'b', parent: 0, assignee_id: 'other' }, { content: 'c' }],
  }
  // Something a newer version might have added.
  Object.assign(data.tasks[2], { surprise: true })
  const tasks = expand(data, '2028-03-01', { project_id: 'p', sections: ['s'], people: ['me'] }, newId)
  expect(tasks[0]).toMatchObject({ content: 'a', project_id: 'p', section_id: 's', due_date: '2028-02-27', due_time: '10:00', assignee_id: 'me' })
  expect(tasks[1]).toEqual({ id: tasks[1].id, content: 'b', project_id: 'p', parent_id: tasks[0].id, due_date: null })
  expect(tasks[2]).toEqual({ id: tasks[2].id, content: 'c', project_id: 'p', section_id: null, due_date: null })
  expect(firstDay(data, '2027-01-01')).toBe('2027-01-04')
})

test('repeating tasks start on a day that fits', () => {
  // A Friday.
  expect(fit('FREQ=WEEKLY;BYDAY=MO,WE', '2027-01-01')).toBe('2027-01-04')
  expect(fit('FREQ=WEEKLY;BYDAY=FR', '2027-01-01')).toBe('2027-01-01')
  expect(fit('FREQ=MONTHLY;BYMONTHDAY=-1', '2027-02-10')).toBe('2027-02-28')
  expect(fit('FREQ=MONTHLY;BYMONTHDAY=31', '2027-02-10')).toBe('2027-02-28')
  expect(fit('FREQ=MONTHLY;BYMONTHDAY=5', '2027-01-06')).toBe('2027-02-05')
  expect(fit('FREQ=WEEKLY', '2027-01-06')).toBe('2027-01-06')
  expect(fit(undefined, '2027-01-06')).toBe('2027-01-06')
})

test('describes days and templates', () => {
  expect([-1, 0, 2, 7, -14, 21, -15].map(describeDay)).toEqual(['1 day before', 'on the day', '2 days after', '1 week after', '2 weeks before', '3 weeks after', '15 days before'])
  expect(EXAMPLES.map(({ data }) => describe(data))).toEqual(['18 tasks, 4 sections', '13 tasks, 4 sections', '7 tasks, 2 sections'])
  expect(describe({ ...EXAMPLES[0].data, kind: 'task', tasks: [{ content: 'a' }, { content: 'b', parent: 0 }] })).toBe('A task with 1 subtask')
})

test('keeps what waits for a day or for another task', () => {
  const first = task('a', { waits_for: 'b', position: 1 })
  const second = task('b', { wait_until: '2026-05-01', position: 2 })
  const data = snapshot({ kind: 'project', color: 'blue', layout: 'list', sections: [], tasks: [first, second] }, '2026-05-11')
  let id = 0
  const made = expand(data, '2026-06-11', { project_id: 'p', sections: [], people: [] }, () => `n${id++}`)
  expect(made.map(({ id, waits_for, wait_until }) => ({ id, waits_for, wait_until }))).toEqual([
    { id: 'n0', waits_for: 'n1', wait_until: undefined }, { id: 'n1', waits_for: undefined, wait_until: '2026-06-01' },
  ])
})

test('changing a template keeps what can’t be seen while doing that', () => {
  const weekly = { content: 'Bins', day: 0, recurrence: 'FREQ=WEEKLY;BYDAY=MO', assignee_id: 'a', turns: ['a', 'b'] }
  const data = { version: 1 as const, kind: 'project' as const, color: 'blue', layout: 'list' as const, sections: [], tasks: [weekly] }
  const on = '2026-05-13'
  const [input] = expand(data, on, { project_id: 'p', sections: [], people: [] }, () => 'n')
  expect(input.due_date).toBe('2026-05-18')
  const given = { n: { day: 0, assignee_id: 'a', turns: ['a', 'b'], due_date: input.due_date } }
  const again = (extra: object) => snapshot({ ...data, tasks: [task('Bins', { ...input, content: 'Bins', ...extra })] }, on, given).tasks[0]
  expect(again({})).toEqual(weekly)
  expect(again({ due_date: '2026-05-25' })).toMatchObject({ day: 12, turns: ['a', 'b'] })
})

test('lets links between tasks go to the new ones', () => {
  const link = (id: string) => `[x](${location.origin}/today?task=${id})`
  const data = snapshot({ ...base, sections: [], tasks: [task('a', { content: `Do ${link('b')}`, description: `${link('b')} and ${link('other')}` }), task('b', { position: 1 }), task('c', { position: 2 })] }, '2027-01-01')
  expect(data.tasks.map(({ was }) => was)).toEqual([undefined, 'b', undefined])
  let next = 0
  const made = expand(data, '2027-01-01', { project_id: 'q', sections: [], people: [] }, () => `n${next++}`)
  expect(made[0]).toMatchObject({ content: `Do ${link('n1')}`, description: `${link('n1')} and ${link('other')}` })
})
