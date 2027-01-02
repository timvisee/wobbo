# How it works

```
 Browser                                  Server
┌───────────────────────────────┐        ┌──────────────────────────────┐
│ Pages (Svelte)                │        │ Handlers (Axum)              │
│   ↑ show          ↓ change    │        │   check access, then change  │
│ Copy of your data, and a      │  JSON  │   ↓                          │
│ queue of changes, both kept   │ ─────→ │ PostgreSQL or SQLite         │
│ on the device                 │ ←───── │   ↓                          │
│                               │ events │ Live updates and webhooks    │
└───────────────────────────────┘        └──────────────────────────────┘
```

## A change, from click to everyone's screen

1. You check off a task. The app changes its own copy, so you see it right away.
2. The change goes in a queue that is kept on the device. It stays there until the
   server has it, also when you're offline or close the app. Deleting a project waits there
   for up to half a minute, so that it can be undone.
3. The server checks whether you may do this, saves it, and tells the devices of everyone in the
   project that something changed.
4. Those load the new state. Webhooks for the project are sent.
   Devices mention which version they have, so the answer is empty when that is still the latest.

The app loads all open tasks at once, and filters them itself. That is why pages
open right away and work offline. Completed tasks, the trash and statistics are only
loaded when you look at them.

Changes can arrive late, or twice when an answer got lost. IDs are therefore made on
the device, and completing a repeating task mentions which date it was for.

Pages that few people need to start, such as the settings, are separate files. The
service worker stores all of them, and keeps those of the previous version for when
that is still open during an upgrade.

## The parts

- `src/` is the server, using Axum and sqlx. Queries and `migrations/` stick to
  the SQL that PostgreSQL and SQLite share, so there is one version of each.
- `web/` is the interface, using Svelte.
- `android/` and `ios/` are the apps, see [Android app](android.md) and [iOS app](ios.md).
- Changes are made in `web/src/lib/actions.ts`, which applies them locally and
  puts them in a queue. `web/src/lib/sync.svelte.ts` sends the queue and loads the
  result. Changes may arrive late or twice, so the server has to handle that.
- `src/api.rs` is the public API. `tests/public_api.rs` checks every response against
  `docs/openapi.json`, so change them together, and only in compatible ways.
- Recurrence is calculated in `src/recurrence.rs`, and predicted while offline by
  `web/src/lib/recurrence.ts`. Both are tested with `tests/recurrence.json`. Typed text is understood by
  `web/src/lib/quickadd.ts` and `src/quickadd.rs`, tested with `tests/quickadd.json`.
  Markdown is understood by `web/src/lib/prose.ts` and both apps, tested with `tests/markdown.json`.
- Handlers that write start with `app.write()`, which lets one change run at a time.
  That keeps read, check and write together on PostgreSQL too.
- Triggers notice every change to a task, for webhooks. `src/changes.rs` turns those into events when
  the transaction of `app.write()` commits, so code that changes tasks doesn't have to do anything.
- `src/sync.rs` follows accounts at another app. It asks what changed, often for who has the app open and
  less and less for who doesn't. When to ask next is in the database, so several servers can share the work.
  Set `WOBBO_SYNC_API` to use an imitation of that app, like `tests/sync.rs` does.
  `src/sync/there.rs` sends changes to it. Each task keeps what it was on both sides when they were last the same, so
  only what changed since goes along. What is sent is stored first, and sent again with the same IDs if no answer
  comes, which does nothing the second time. `tests/sync_both.rs` makes random changes on both sides, with lost
  answers and errors in between, and checks that both end up the same.
- The core of syncing only knows Wobbo's own [format](sync-format.md), in `src/sync/format.rs`, and so do the limits that
  keep it safe. `src/sync/todoist.rs` translates that for the other app, and `peer.rs` sends it to another Wobbo as it is,
  where `server.rs` answers. For one more app, write a translator and add it to `remote.rs`. `tests/sync_wobbo.rs` lets
  real servers sync with each other.
- Two people can sync the same project of another app. `src/sync/twice.rs` decides when the second one joins the first,
  which needs both of their keys to have it there, and merges projects that are here twice.
- `src/transfer.rs` copies everything to another database. It finds the tables by itself, but
  only knows `TEXT` and `BIGINT`, so use those in migrations.
- Dates and times have no timezone: 9:00 is 9:00 wherever you are.

## Security

- Passwords are hashed with Argon2, and weak ones are refused.
- Sessions, links and keys are long random texts. Someone who reads along can use them,
  which is why you want HTTPS.
- A task that you have no access to doesn't exist as far as the server tells you.
- Links for guests, walls and calendars show what they are for and nothing else.
- Webhooks can't reach the network of the server, unless an administrator made them.
