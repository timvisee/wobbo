// Reads checklists in plain text or Markdown. Lists follow CommonMark, and the
// checkboxes are those of GitHub Flavored Markdown.

import { Nesting, baseName, cut, fingerprint, newProject, newTask, openParents, quote, splitLabels, type Context, type ImportProject, type ImportTask } from './importing'

const ITEM = /^(\s*)(?:[-*+•]|\d{1,9}[.)])\s+(?:\[([ xX-])\](?:\s+|$))?(.*)$/

export function readChecklist(path: string, text: string, context: Context): ImportProject {
  // Properties at the top, which note apps add.
  const body = text.replace(/^---\r?\n[\s\S]*?\r?\n---[ \t]*(?:\r?\n|$)/, (match) => '\n'.repeat(match.split('\n').length - 1))
  const lines = body.split(/\r\n|\n|\r/).map((line) => line.replace(/^\s+/, (space) => space.replaceAll('\t', '    ')).trimEnd())
  const project = newProject(context, baseName(path), `text:${fingerprint(text)}`)
  // Without a list, every line is a task.
  const plain = !lines.some((line) => ITEM.test(line))
  const headings = lines.filter((line) => /^#{1,6}\s+\S/.test(line))
  const titles = headings.filter((line) => /^#\s/.test(line))
  // A single large heading at the top is what the list is called.
  let title = titles.length === 1 && headings[0] === titles[0] && lines.find((line) => line.trim()) === titles[0]

  const nesting = new Nesting()
  let current: { item: ImportTask; indent: number; notes: string[] } | undefined
  const finish = () => {
    if (current?.notes.length) current.item.task.description = cut([current.item.task.description, current.notes.join('\n').trim()].filter(Boolean).join('\n\n'), 20_000)
    current = undefined
  }
  for (const [number, line] of lines.entries()) {
    if (!line.trim()) {
      if (current?.notes.length) current.notes.push('')
      continue
    }
    const heading = /^#{1,6}\s+(.*?)(?:\s+#+)?$/.exec(line)
    const item = ITEM.exec(line)
    const indent = line.length - line.trimStart().length
    if (heading?.[1]) {
      finish()
      nesting.clear()
      if (title) Object.assign(project, { name: cut(unescape(heading[1]), 120), inbox: false })
      else project.sections.push(cut(unescape(heading[1]), 120))
      title = false
    } else if (/^ {0,3}([-*_])(?:\s*\1){2,}$/.test(line)) {
      // A line across the page.
      finish()
    } else if (item ? item[3].trim() : plain) {
      finish()
      const { content, labels } = splitLabels(unescape(item ? item[3] : line).trim())
      const task = newTask(content, [], { labels })
      // When it was completed isn't known, so it doesn't count for the statistics.
      if (item?.[2]?.trim()) Object.assign(task, { completed_at: Date.now(), done: [] })
      task.parent = nesting.add(indent, project.tasks.length)
      if (task.parent === undefined && project.sections.length) task.section = project.sections.length - 1
      project.tasks.push(task)
      current = { item: task, indent, notes: [] }
    } else if (current && indent > current.indent) {
      current.notes.push(unescape(line.trim()))
    } else if (!item) {
      finish()
      project.problems.push(`Line ${number + 1} isn't part of a list, so it's left out: ${quote(line.trim())}`)
    }
  }
  finish()
  openParents(project.tasks)
  return project
}

/** Characters that have a meaning in Markdown can have a backslash. */
const unescape = (text: string) => text.replace(/\\([!-/:-@[-`{-~])/g, '$1')
