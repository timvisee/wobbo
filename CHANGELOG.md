# Changelog

What changed in each version of Wobbo. Before you upgrade, [make a backup](docs/backups.md).

## 0.1.0 (unreleased)

The first release of Wobbo, a todo app for yourself, your household or your team, that you host yourself.
It's young: expect changes, and keep backups.

### Tasks

- Type it like you'd say it: `Water plants every 3 days @home p2` sets the date, repeat, label and priority. There is an
  [overview of what you can type](docs/dates.md).
- Projects as a list or a board, with sections, nested subtasks, labels, priorities, comments and templates.
- Repeats that can end, and flexible ones for chores that are due *about* every two weeks.
- Tasks that wait for a day, or for another task.
- **Plan my day** goes through what's open, and helps you choose what to do today.
- Search, undo, a trash, an activity list, statistics, and keyboard shortcuts for nearly everything.

### Together

- Share projects, assign tasks, and take turns with chores.
- Links for guests, who can look, add, check off or change tasks without an account.
- A wall display for a tablet in the kitchen.

### Everywhere

- Works without a connection in the browser and on phones, and catches up by itself.
- An [Android app](docs/android.md), in beta. The APK is with this release.
- Reminders and other notifications in the browser, on Android and by email, and a calendar feed.
- Light and dark, with your own colors and fonts, also per project.

### Moving in, and connecting

- Import from other todo apps, another Wobbo or a file. Importing again doesn't make duplicates.
- [Keep projects in sync](docs/features.md#keep-in-sync-with-another-app) with another app or another Wobbo, in one or both directions.
- An [API](docs/api.md) with limited keys, and [webhooks](docs/webhooks.md).

### Hosting

- One program with PostgreSQL or SQLite, as a Docker image for amd64 and arm64 on Docker Hub (`timvisee/wobbo`) and GitHub
  (`ghcr.io/timvisee/wobbo`).
- Invites or open sign-up, [single sign-on](docs/single-sign-on.md), two-step sign-in, and limits against guessing passwords.
- Administration with people, server settings, an audit log, maintenance mode and email when something fails.
- Daily [backups](docs/backups.md), and import and export of everything you have.

### Good to know

- Attachments aren't there yet.
- Keeping projects in sync is new. It never removes many tasks at once without asking, but make a backup before you start.
