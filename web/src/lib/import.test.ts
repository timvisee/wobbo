import { expect, test } from 'vitest'
import { deflateRawSync } from 'node:zlib'
import { decode, readCsv, readImport, readSchedule, readZip } from './import'
import { cleanLabel, readRule } from './importing'

const today = '2026-12-28' // A Monday.
let ids = 0
const readAll = (name: string, text: string | Uint8Array<ArrayBuffer>) =>
  readImport(name, typeof text === 'string' ? new TextEncoder().encode(text) : text, today, () => String(++ids))
const read = async (name: string, text: string | Uint8Array<ArrayBuffer>) => (await readAll(name, text)).projects

const CSV = `\uFEFFTYPE,CONTENT,DESCRIPTION,IS_COLLAPSED,PRIORITY,INDENT,AUTHOR,RESPONSIBLE,DATE,DATE_LANG,TIMEZONE,DURATION,DURATION_UNIT,DEADLINE,DEADLINE_LANG
meta,view_style=board,,,,,,,,,,,,,
task,Loose,,,4,1,Anna (1),,,en,Europe/Amsterdam,,None,,
,,,,,,,,,,,,,,
section,"Chores, daily",,,,,,,,,,,,,
task,"Say ""hi"" @people now @fun","Two
lines",,1,1,Anna (1),,every! 3 days at 9am,en,Europe/Amsterdam,,None,2027-01-05,en
note,First comment,,,,,Anna (1),,2026-11-01T16:08:00Z,,,,,,
task,Child,,,2,2,Anna (1),,jeden Tag,de,Europe/Amsterdam,,None,,
task,Grandchild,,,3,3,Anna (1),,,en,Europe/Amsterdam,,None,,
section,Later,,,,,,,,,,,,,
task,Last,,,4,1,Anna (1),,,en,Europe/Amsterdam,,None,,
`

test('splits CSV', () => {
  expect(readCsv('a,"b ""c"", d",\r\n\r\n"x\ny",,z')).toEqual([['a', 'b "c", d', ''], ['x\ny', '', 'z']])
  expect(readCsv('a,b\n1,')).toEqual([['a', 'b'], ['1', '']])
})

test('reads a project', async () => {
  const [project] = await read('Home [2203306141].csv', CSV)
  expect(project).toMatchObject({ name: 'Home', inbox: false, layout: 'board', sections: ['Chores, daily', 'Later'], problems: ['“Child”: the date “jeden Tag” wasn\'t understood, so it\'s in the description'] })
  const [loose, hi, child, grandchild, last] = project.tasks
  expect(project.tasks).toHaveLength(5)
  expect(loose.section).toBeUndefined()
  expect(hi).toMatchObject({
    section: 0,
    task: { content: 'Say "hi" now', description: 'Two\nlines\n\nDeadline: 2027-01-05', priority: 1, labels: ['people', 'fun'], due_date: today, due_time: '09:00', recurrence: 'FREQ=DAILY;INTERVAL=3;FROM=DONE' },
    comments: [{ content: 'First comment', at: Date.UTC(2026, 10, 1, 16, 8) }],
  })
  expect(child).toMatchObject({ parent: 1, task: { description: 'Date: jeden Tag', priority: 2 } })
  expect(grandchild.parent).toBe(2)
  expect(last).toMatchObject({ section: 1 })
  expect(last.parent).toBeUndefined()
  expect((await read('Inbox [1].csv', CSV))[0].inbox).toBe(true)
  await expect(read('x.csv', 'a,b\n1,2')).rejects.toThrow('no column with the names of tasks')
})

test.each([
  ['2027-03-01', { due_date: '2027-03-01' }],
  ['2027-03-01T09:30:00', { due_date: '2027-03-01', due_time: '09:30' }],
  ['Dec 26', { due_date: '2026-12-26' }],
  ['26 Dec 14:00', { due_date: '2026-12-26', due_time: '14:00' }],
  ['Jan 5', { due_date: '2027-01-05' }],
  ['Jan 5 2025', { due_date: '2025-01-05' }],
  ['every day', { due_date: today, recurrence: 'FREQ=DAILY' }],
  ['every 26 dec', { due_date: '2027-12-26', recurrence: 'FREQ=YEARLY' }],
  ['every 15th Apr', { due_date: '2027-04-15', recurrence: 'FREQ=YEARLY' }],
  ['every full moon', undefined],
  ['every day until March', undefined],
  ['every day ending 2020-10-08', { due_date: today, recurrence: 'FREQ=DAILY;UNTIL=20201008' }],
  ['every day at 9:00 ending 2027-07-23', { due_date: today, due_time: '09:00', recurrence: 'FREQ=DAILY;UNTIL=20270723' }],
  ['', {}],
])('understands %s', (text, expected) => {
  const schedule = readSchedule(text, 'en', today)
  expect(schedule && JSON.parse(JSON.stringify(schedule))).toEqual(expected)
})

/** Build a ZIP file the way most tools do. */
function zip(files: [string, string][]) {
  const parts: Buffer[] = []
  const list: Buffer[] = []
  let offset = 0
  for (const [name, text] of files) {
    const data = deflateRawSync(text)
    const local = Buffer.alloc(30)
    local.writeUInt32LE(0x04034b50)
    local.writeUInt16LE(Buffer.byteLength(name), 26)
    const central = Buffer.alloc(46)
    central.writeUInt32LE(0x02014b50)
    central.writeUInt16LE(8, 10)
    central.writeUInt32LE(data.length, 20)
    central.writeUInt16LE(Buffer.byteLength(name), 28)
    central.writeUInt32LE(offset, 42)
    parts.push(local, Buffer.from(name), data)
    list.push(central, Buffer.from(name))
    offset += 30 + Buffer.byteLength(name) + data.length
  }
  const end = Buffer.alloc(22)
  end.writeUInt32LE(0x06054b50)
  end.writeUInt16LE(files.length, 10)
  end.writeUInt32LE(offset, 16)
  return new Uint8Array(Buffer.concat([...parts, ...list, end]))
}

test('reads ZIP files', async () => {
  expect((await readZip(zip([['é.csv', 'x'], ['b', 'y'.repeat(9000)]]))).map(([name, bytes]) => [name, decode(bytes)])).toEqual([['é.csv', 'x'], ['b', 'y'.repeat(9000)]])
  const projects = await read('backup.zip', zip([['Home [1].csv', CSV], ['Work [2].csv', CSV], ['notes.txt', '']]))
  expect(projects.map(({ name }) => name)).toEqual(['Home', 'Work'])
  await expect(read('x.zip', 'nothing')).rejects.toThrow("can't be read")
})

test('reads our own export', async () => {
  const task = (id: string, extra: object) => ({ id, project_id: 'p', content: id, description: '', priority: 4, labels: [], section_id: null, parent_id: null, completed_at: null, created_at: 5, ...extra })
  const [project] = await read('wobbo.json', JSON.stringify({
    user: { name: 'Anna' },
    projects: [{ id: 'p', name: 'Home', color: 'teal', layout: 'list', archived: true, is_inbox: false }],
    sections: [{ id: 's', project_id: 'p', name: 'A' }],
    tasks: [task('child', { parent_id: 'parent' }), task('parent', { section_id: 's', completed_at: 9 })],
    comments: [{ task_id: 'parent', user_name: 'Ben', content: 'Hi', created_at: 7 }],
  }))
  expect(project).toMatchObject({ archived: true, sections: ['A'] })
  expect(project.tasks[0]).toMatchObject({ section: 0, completed_at: 9, comments: [{ content: 'Ben: Hi', at: 7 }] })
  expect(project.tasks[1]).toMatchObject({ parent: 0 })
  await expect(read('x.json', '[]')).rejects.toThrow("isn't an export")
})

test('reads CSV from other programs', async () => {
  expect(readCsv('a;b\n"x;y";1,5')).toEqual([['a', 'b'], ['x;y', '1,5']])
  expect(readCsv('sep=;\r\na;b,c\r\n1;2')).toEqual([['a', 'b,c'], ['1', '2']])
  expect(readCsv('a\tb\n1\t"2\t3"')).toEqual([['a', 'b'], ['1', '2\t3']])
  // Quotes that are nowhere closed, or in the middle.
  expect(readCsv('a,b\n5" pipe,x\n1, "2"\ny,"open, z')).toEqual([['a', 'b'], ['5" pipe', 'x'], ['1', '2'], ['y', 'open, z']])
  const long = 'x'.repeat(5_000_000)
  expect(readCsv(`a,b\n"${long}",1`)[1][0]).toHaveLength(long.length)
  expect(decode(new Uint8Array([0xff, 0xfe, 0xe9, 0]))).toBe('é')
  expect(decode(new Uint8Array([0x63, 0xe9]))).toBe('cé')
})

test('reads many rows quickly', async () => {
  const rows = Array.from({ length: 20_000 }, (_, i) => `task,Task ${i},"Some, text",4,${(i % 3) + 1},every day,en`)
  const [project] = await read('Big.csv', ['TYPE,CONTENT,DESCRIPTION,PRIORITY,INDENT,DATE,DATE_LANG', ...rows].join('\n'))
  expect(project.tasks).toHaveLength(20_000)
})

test('keeps what is odd in a project', async () => {
  const [project] = await read('Odd.csv', `TYPE,CONTENT,PRIORITY,INDENT,DATE,DATE_LANG,DURATION,DURATION_UNIT,RESPONSIBLE
task,A,4,1,2027-02-31,en,None,None,
task,B,4,3,20270105,en,30,minute,Ben (12)
task,C,4,3,2027/1/5 9:30 PM,en,,,
task,D,4,2,05/01/2027,en,,,
milestone,E,,,,,,,
note,F,,,,,,,
`)
  expect(project.tasks.map(({ parent }) => parent)).toEqual([undefined, 0, 0, 0])
  expect(project.tasks.map(({ task }) => [task.due_date, task.due_time])).toEqual([[undefined, undefined], ['2027-01-05', undefined], ['2027-01-05', '21:30'], [undefined, undefined]])
  expect(project.tasks[1].task.description).toBe('Duration: 30 minutes\n\nAssigned to: Ben')
  expect(project.problems).toEqual([expect.stringContaining('2027-02-31'), expect.stringContaining('05/01/2027'), expect.stringContaining('Row 6 is a “milestone”')])
  expect(project.tasks[3].comments).toEqual([{ content: 'F', at: undefined }])
})

test('reads a table by the names of its columns', async () => {
  const projects = await read('tasks.csv', `Task ID;Parent;Title;List;Section;Due Date;Priority;Tags;Status;Completed At;Repeat;Mood
2;1;Child;Home;;;Low;;Open;;;
1;;Parent @fun;Home;Daily;24/12/2026 14:30;High;"a, b c";;;weekly;good
3;;Old;Work;;03/02/2026;None;;Completed;05/02/2026;;
4;4;Self;Work;;;Vague;;done;;;
;;;Work;;;;;;;;
`)
  expect(projects.map(({ name, sections }) => [name, sections])).toEqual([['Home', ['Daily']], ['Work', []]])
  const [[parent, child], [old, self]] = projects.map(({ tasks }) => tasks)
  expect(parent).toMatchObject({ section: 0, task: { content: 'Parent', priority: 1, labels: ['fun', 'a', 'b-c'], due_date: '2026-12-24', due_time: '14:30', recurrence: 'FREQ=WEEKLY' } })
  expect(child).toMatchObject({ parent: 0, task: { content: 'Child', priority: 3 } })
  expect(old).toMatchObject({ completed_at: new Date('2026-02-05T12:00').getTime(), task: { due_date: '2026-02-03' } })
  expect(self.done).toEqual([])
  expect(self.parent).toBeUndefined()
  expect(projects.flatMap(({ problems }) => problems)).toEqual([expect.stringContaining('Mood'), expect.stringContaining('Row 6 has no name'), expect.stringContaining('“Vague”')])
  await expect(read('x.csv', '')).rejects.toThrow('no column')
})

test('reads checklists', async () => {
  const [project] = await read('list.md', `---
tags: x
---
# Move house

Some words.

- [ ] Pack @boxes
    With tape
\t- [x] Books
\t\t- [ ] Heavy \\*ones\\*
- [X] Paint

## Later
1. First
   - Below
* * *
- [ ]
`)
  expect(project).toMatchObject({ name: 'Move house', sections: ['Later'], problems: [expect.stringContaining('Line 6')] })
  const list = project.tasks.map(({ task, parent, section, completed_at }) => [task.content, parent, section, !!completed_at])
  expect(list).toEqual([['Pack', undefined, undefined, false], ['Books', 0, undefined, false], ['Heavy *ones*', 1, undefined, false], ['Paint', undefined, undefined, true], ['First', undefined, 0, false], ['Below', 4, undefined, false]])
  expect(project.tasks[0].task).toMatchObject({ labels: ['boxes'], description: 'With tape' })
  // Without a date it doesn't count for the statistics of today.
  expect(project.tasks[3].done).toEqual([])
  const [plain] = await read('groceries.txt', '\uFEFFMilk\r\n\r\nBread\r\n  Whole grain\r\n')
  expect(plain.tasks.map(({ task, parent }) => [task.content, parent])).toEqual([['Milk', undefined], ['Bread', undefined], ['Whole grain', 1]])
})

const TODO = (lines: string) => `BEGIN:VTODO\n${lines}\nEND:VTODO`
const ICS = (...items: string[]) => ['BEGIN:VCALENDAR', 'VERSION:2.0', 'X-WR-CALNAME:Home\\, sweet', ...items, 'END:VCALENDAR', ''].join('\n').replaceAll('\n', '\r\n')

test('reads tasks from a calendar', async () => {
  const [project] = await read('home.ics', ICS(
    TODO('UID:child\nRELATED-TO;RELTYPE=PARENT:parent\nSUMMARY:Child\nPRIORITY:5\nSTATUS:COMPLETED\nCOMPLETED:20261201T120000Z\nPERCENT-COMPLETE:100'),
    TODO('UID:parent\nSUMMARY:A long\n  name\\, with\\; signs\\nand lines\nDESCRIPTION:One\\nTwo\\\\n\nCATEGORIES:a\\,b,c\nCATEGORIES:d e\nPRIORITY:2\nDUE;TZID="Europe/Berlin":20270105T093000\nRRULE:FREQ=WEEKLY;BYDAY=TU,TH\nCREATED:20260101T000000Z\nBEGIN:VALARM\nDESCRIPTION:Ignored\nTRIGGER:-PT15M\nEND:VALARM'),
    TODO('UID:plain\nSUMMARY:Plain\nDTSTART;VALUE=DATE:20270201\nDUE;VALUE=DATE:20270210\nPRIORITY:9\nCOMMENT:Hi'),
    TODO('UID:a\nRELATED-TO:b\nSUMMARY:A\nDTSTART:20270201T100000\nDURATION:PT15H\nRRULE:FREQ=MONTHLY;BYDAY=2MO;COUNT=3'),
    TODO('UID:b\nRELATED-TO:a\nSUMMARY:B\nSTATUS:CANCELLED\nDUE:whenever'),
    'BEGIN:VEVENT\nUID:e\nSUMMARY:Party\nEND:VEVENT',
  ))
  const byName = (name: string) => project.tasks.find(({ task }) => task.content.startsWith(name))!
  expect(project.name).toBe('Home, sweet')
  expect(byName('A long')).toMatchObject({ task: { content: 'A long name, with; signs and lines', description: 'One\nTwo\\n', labels: ['a,b', 'c', 'd-e'], priority: 1, due_date: '2027-01-05', due_time: '09:30', recurrence: 'FREQ=WEEKLY;BYDAY=TU,TH', at: Date.UTC(2026, 0, 1) } })
  expect(byName('Child')).toMatchObject({ parent: project.tasks.indexOf(byName('A long')), completed_at: Date.UTC(2026, 11, 1, 12), task: { priority: 2 } })
  expect(byName('Plain')).toMatchObject({ task: { due_date: '2027-02-10', wait_until: '2027-02-01', priority: 3 }, comments: [{ content: 'Hi' }] })
  expect(byName('A').task.content).toBe('A long name, with; signs and lines')
  const a = project.tasks.find(({ task }) => task.content === 'A')!
  expect(a.task).toMatchObject({ due_date: '2027-02-02', due_time: '01:00', description: 'Repeats: FREQ=MONTHLY;BYDAY=2MO;COUNT=3' })
  expect(project.tasks).toHaveLength(5)
  expect(project.problems).toHaveLength(4)
  await expect(read('x.ics', 'nothing')).rejects.toThrow("isn't a calendar")
})

test.each([
  ['FREQ=DAILY;INTERVAL=1', 'FREQ=DAILY'],
  ['FREQ=DAILY;BYDAY=MO,TU', 'FREQ=WEEKLY;BYDAY=MO,TU'],
  ['FREQ=WEEKLY;INTERVAL=2;WKST=MO;BYDAY=SU', 'FREQ=WEEKLY;INTERVAL=2;BYDAY=SU'],
  ['FREQ=WEEKLY;INTERVAL=2;WKST=SU;BYDAY=SU', undefined],
  ['FREQ=MONTHLY;BYMONTHDAY=28,29,30,31;BYSETPOS=-1', 'FREQ=MONTHLY;BYMONTHDAY=31'],
  ['FREQ=MONTHLY;BYMONTHDAY=-1', 'FREQ=MONTHLY;BYMONTHDAY=-1'],
  ['FREQ=YEARLY;BYMONTH=1;BYMONTHDAY=5', 'FREQ=YEARLY;BYMONTHDAY=5'],
  ['FREQ=YEARLY;BYMONTH=2', undefined],
  ['FREQ=MONTHLY;BYDAY=1MO', 'FREQ=MONTHLY;BYDAY=1MO'],
  ['FREQ=MONTHLY;INTERVAL=2;BYDAY=FR;BYSETPOS=-1', 'FREQ=MONTHLY;INTERVAL=2;BYDAY=-1FR'],
  ['FREQ=MONTHLY;BYDAY=5MO', undefined],
  ['FREQ=MONTHLY;BYDAY=MO', undefined],
  ['FREQ=DAILY;UNTIL=20270201', 'FREQ=DAILY;UNTIL=20270201'],
  ['UNTIL=20270201T225959Z;FREQ=DAILY;INTERVAL=2', 'FREQ=DAILY;INTERVAL=2;UNTIL=20270201'],
  ['FREQ=HOURLY', undefined],
  ['nonsense', undefined],
])('turns %s into a rule', (rule, expected) => {
  expect(readRule(rule, '2027-01-05')).toBe(expected)
})

test('finds parents within the same project', async () => {
  const projects = await read('tasks.csv', `Project,Task,Parent task,Status,Completed
Home,Kitchen,,,
Home,Clean oven,Kitchen,Done,
Office,Kitchen,,,
Office,Fix sink,Kitchen,,
Office,Lost,Nowhere,,
`)
  expect(projects.map(({ tasks }) => tasks.map(({ parent }) => parent))).toEqual([[undefined, 0], [undefined, 0, undefined]])
  expect(projects[1].problems).toEqual([expect.stringContaining('“Nowhere”')])
  expect(projects[0].tasks[1].done).toBeDefined()
})

test('reads the data of another app, with completed tasks', async () => {
  const lists = {
    projects: [
      { id: 'b', name: 'Home', color: 'berry_red', view_style: 'board', child_order: 2 },
      { id: 'a', name: 'My tasks', inbox_project: true, child_order: 1 },
      { id: 'x', name: 'Gone', is_deleted: true },
    ],
    sections: [{ id: 's', project_id: 'b', name: 'Kitchen' }],
    items: [
      { id: '2', project_id: 'b', parent_id: '1', content: 'Oven', child_order: 1, checked: true, completed_at: '2026-12-01T10:00:00.000000Z' },
      { id: '1', project_id: 'b', section_id: 's', content: 'Clean', priority: 4, labels: ['weekend'], child_order: 1, due: { date: '2026-12-07', string: 'every monday', lang: 'en', is_recurring: true } },
      { id: '3', project_id: 'b', content: 'Call', due: { date: '2027-01-05T09:30:00', string: '5 jan 9:30', is_recurring: false } },
      { id: '4', project_id: 'b', content: 'Deleted', is_deleted: true },
      { id: '6', project_id: 'x', content: 'In a deleted project' },
      { id: '7', project_id: 'a', content: 'Odd', due: { date: '2027-01-05', string: 'jeden Tag', lang: 'de', is_recurring: true } },
    ],
    completed: { items: [{ id: '99', task_id: '5', project_id: 'a', content: 'Old', completed_at: '2025-01-02T10:00:00Z' }] },
    notes: [{ item_id: '3', content: 'Hello', posted_at: '2026-12-01T10:00:00Z' }],
  }
  const check = (projects: Awaited<ReturnType<typeof read>>) => {
    expect(projects.map(({ name, inbox, layout, color, key }) => [name, inbox, layout, color, key])).toEqual([['My tasks', true, 'list', 'gray', 'csv:a'], ['Home', false, 'board', 'red', 'csv:b']])
    const [inbox, home] = projects.map(({ tasks }) => tasks)
    expect(home.map(({ task, parent, section, source }) => [task.content, parent, section, source])).toEqual([['Call', undefined, undefined, '3'], ['Clean', undefined, 0, '1'], ['Oven', 1, undefined, '2']])
    expect(home[0]).toMatchObject({ task: { due_date: '2027-01-05', due_time: '09:30', priority: 4 }, comments: [{ content: 'Hello' }] })
    expect(home[1].task).toMatchObject({ priority: 1, labels: ['weekend'], due_date: '2026-12-07', recurrence: 'FREQ=WEEKLY;BYDAY=MO' })
    expect(home[2].completed_at).toBe(Date.UTC(2026, 11, 1, 10))
    expect(inbox.find(({ task }) => task.content === 'Old')).toMatchObject({ source: '5', completed_at: Date.UTC(2025, 0, 2, 10) })
    expect(projects[0].problems).toEqual([expect.stringContaining('jeden Tag')])
  }
  check(await read('data.json', JSON.stringify(lists)))
  await expect(read('x.json', '{"a": [1]}')).rejects.toThrow("isn't an export")
  await expect(read('x.json', '{')).rejects.toThrow("can't be read")
})

test('completed rows and other downloads of a file', async () => {
  const head = 'TYPE,CONTENT,INDENT,CHECKED,COMPLETED_AT'
  const [project] = await read('Home (2).csv', `${head}\ntask,A,1,true,\ntask,B,1,,2026-12-01\ntask,C,1,true,2026-12-01\ntask,D,2,false,\n`)
  expect(project.name).toBe('Home')
  expect(project.tasks.map(({ completed_at }) => !!completed_at)).toEqual([true, true, false, false])
})

test('a repeating task stays open, with every time that it was completed', async () => {
  const task = { id: '1', project_id: 'a', content: 'Water', due: { date: '2027-01-05', string: 'every day', is_recurring: true } }
  const [project] = await read('data.json', JSON.stringify({
    projects: [{ id: 'a', name: 'Home' }],
    completed: [{ ...task, checked: false, completed_at: '2026-12-01T10:00:00Z' }, { ...task, completed_at: '2026-12-02T10:00:00Z' }, { id: '2', project_id: 'a', content: 'Once', completed_at: '2026-12-03T10:00:00Z' }],
    items: [{ ...task, checked: false, completed_at: null }],
  }))
  const [water, once] = project.tasks
  expect(water.completed_at).toBeUndefined()
  expect(water.done).toEqual([{ at: Date.UTC(2026, 11, 1, 10) }, { at: Date.UTC(2026, 11, 2, 10) }])
  expect(once).toMatchObject({ completed_at: Date.UTC(2026, 11, 3, 10) })
  expect(once.done).toBeUndefined()
})

test('cleans a label to find imported tasks with', () => {
  expect(cleanLabel(' @from  elsewhere ')).toBe('from-elsewhere')
})

test('reads the export of Google Tasks', async () => {
  const lists = {
    kind: 'tasks#taskLists',
    items: [
      { kind: 'tasks#tasks', id: 'L1', title: 'My Tasks', items: [
        { id: 'c', title: 'Tent', status: 'needsAction', parent: 'a', task_type: 'PERSONAL_TASK' },
        { id: 'a', title: 'Camping', notes: 'By the lake', status: 'needsAction', due: '2027-05-03T00:00:00Z', starred: true, created: '2026-11-01T08:00:00Z', links: [{ type: 'email', description: 'Booking', link: 'https://example.com/m' }] },
        { id: 'b', title: 'Pay', status: 'completed', completed: '2026-12-02T10:00:00Z' },
        { id: 'd', title: '', notes: '', status: 'needsAction' },
        { id: 'e', title: 'Gone', status: 'needsAction', deleted: true },
        { id: 'f', title: 'Bins', status: 'needsAction', task_recurrence_id: 'r1' },
        { id: 'g', title: 'Loop', status: 'needsAction', parent: 'g' },
      ] },
      { kind: 'tasks#tasks', id: 'L2', title: 'Empty', items: [] },
    ],
  }
  const [mine, empty] = await read('Tasks.json', JSON.stringify(lists))
  expect([mine.key, mine.name, empty.name, empty.tasks.length]).toEqual(['google:L1', 'My Tasks', 'Empty', 0])
  expect(mine.tasks.map((task) => [task.source, task.task.content, task.parent])).toEqual([['a', 'Camping', undefined], ['c', 'Tent', 0], ['b', 'Pay', undefined], ['f', 'Bins', undefined], ['g', 'Loop', undefined]])
  expect(mine.tasks[0].task).toMatchObject({ due_date: '2027-05-03', priority: 1, description: 'By the lake\n\nBooking: https://example.com/m', at: Date.UTC(2026, 10, 1, 8) })
  expect(mine.tasks[2].completed_at).toBe(Date.UTC(2026, 11, 2, 10))
  expect(mine.problems).toEqual([expect.stringContaining('“Bins” repeats')])
  // One list in a file of its own, and as it is in the ZIP file.
  expect((await read('Shopping.json', JSON.stringify(lists.items[0])))[0].tasks).toHaveLength(5)
  const zipped = await read('takeout.zip', zip([['Takeout/archive_browser.html', '<html>'], ['Takeout/Tasks/Tasks.json', JSON.stringify(lists)]]))
  expect(zipped.map(({ name }) => name)).toEqual(['My Tasks', 'Empty'])
})
