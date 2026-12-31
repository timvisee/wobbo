# Sync format

How Wobbo servers [stay in sync](features.md#keep-in-sync-with-another-app) with each other. Use it for another app or
server that wants to do the same. To only add or read tasks, the [API](api.md) is simpler.

It's a list of changes in JSON, the same in both directions. One side does all the work: it asks the other what
changed, and sends what changed on its own side. Both requests need an [API key](api.md), and only see and change what
that key has access to.

## Find a server

`GET /api/sync/v1` needs no key, and tells whether this is a server that can sync:

```json
{ "app": "wobbo", "version": 1, "available": true, "exports": true, "name": "Our home" }
```

`available` is `false` when an administrator turned syncing off, or during maintenance. `name` can be `null`.
`exports` tells whether `GET /api/sync/v1/export` works, which gives everything that a key has access to at once, also
completed tasks. It's in the format of the export under *Settings, Your data*, and meant to import once.

## Get changes

`GET /api/sync/v1/changes?cursor=…`

```json
{
  "version": 1,
  "cursor": "1798733739133.5f1c.a07e",
  "account": { "id": "019f…", "name": "anna@example.com" },
  "server": "019a…",
  "can_write": true,
  "changes": [
    { "id": "01a2…", "type": "task", "set": { "name": "Water plants", "date": "2027-01-02", "repeat": "FREQ=WEEKLY" } },
    { "id": "01a3…", "type": "task", "deleted": true }
  ]
}
```

Leave out `cursor` the first time, to get everything that is there and still to do. After that, pass the last `cursor`
to get what changed since. Its contents mean nothing outside of that server. When it's too old or not known, you get
everything again, so be ready for things you already have.

## Send changes

`POST /api/sync/v1/changes`

```json
{
  "version": 1,
  "changes": [
    { "change": "c1", "id": "01b7…", "type": "task", "new": true, "set": { "name": "Mow", "project": "019f…" } },
    { "change": "c2", "id": "01a2…", "type": "task", "set": { "date": null } }
  ]
}
```

The answer tells for each change what came of it, by the ID in `change`:

```json
{ "version": 1, "results": { "c1": { "id": "01b7…" }, "c2": { "error": "Task not found", "gone": true } } }
```

- **`change`** is an ID that you make up for the change itself. If no answer comes, send the same changes with the same
  IDs again: what was done already isn't done twice. This is remembered for at least a month.
- **`new`** adds something. The other side uses your `id` if it's free, and otherwise another. The answer has the one
  to use from then on. Later changes in the same request can use yours.
- **`gone`** means that it isn't there, or that the key has no access to it.
- One change that fails doesn't stop the others. Send at most 500 at once.

## Rules

- **Nothing follows from something that is missing.** A field that isn't in `set` didn't change, and something that
  isn't in the list still exists. `null` empties a field.
- **Only `deleted` deletes**, and a server only says that when someone deleted that very task. When a project is
  deleted, or the key loses access, you just stop hearing about it. A task that moves out of sight gets
  `"project": null`.
- **Skip what you don't know**: types, fields and values can be added at any time. What exists won't change its meaning.
  Something that can't work like that would get a new version, at another address.
- **Be careful with much at once.** Wobbo asks its user first before it deletes or changes a lot, whatever the other
  side says.

## Types

| Type | Fields |
| --- | --- |
| `project` | `name`, `color`, `layout` (`list` or `board`), `position`, `inbox`, `archived`, `follows` |
| `section` | `name`, `project`, `position` |
| `task` | See below |
| `comment` | `task`, `text`, `at` |
| `person` | `name`, `email` |
| `member` | `project`, `person` |

Only projects, sections, tasks and comments can be sent. Those can all be added, and only tasks can be changed or
deleted.

| Field of a task | |
| --- | --- |
| `name`, `description` | Text |
| `priority` | `1` (highest) to `4` (none) |
| `date`, `time` | `2027-01-02` and `09:30`, without a timezone |
| `repeat` | An iCalendar rule such as `FREQ=WEEKLY;BYDAY=MO`, with `UNTIL=20271008` for the last day. Wobbo adds some of its own, such as `FLEX=1` for about that often |
| `labels` | List of names |
| `project`, `section`, `parent` | IDs |
| `assignee` | ID of a `person` |
| `done` | Whether it's completed |
| `done_at`, `last_done_at` | When, and when one that repeats was last completed |
| `created_at` | When it was added |
| `position` | Its order in the list |

Moments, such as `created_at`, are in milliseconds since 1970. To complete a task that repeats, send its next `date`
along with `last_done_at`.

## No circles

If a project is synced from one server to the next and then back to the first, every change would go around forever.
`follows` prevents that. It has the IDs of all servers that the project is synced with, also further on. Don't sync a
project if your own server is in there, or one that you already sync it with in another way. The ID of a server is in
`server`.
