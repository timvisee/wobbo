# Changelog

What changed in each version of Wobbo. Before you upgrade, [make a backup](docs/backups.md).

## Unreleased

### New

- Android and iOS: *Try the demo* on the first page, for who has no server yet.

## 0.1.3 (2027-01-02)

Wobbo is apricot now, anyone can try a server in demo mode, and the iPhone app caught up with the other apps.

### New

- Wobbo has a new color: a warm apricot. The usual green is warmer too, and *Apricot* is a color to choose in the
  settings.
- [Demo mode](docs/demo.md), for a server that anyone can try. Visitors open an account with examples in it, which is
  deleted after a day.
- Give a shared project a look that only you see, like its name and color.
- Make someone else the owner of a project, under *Share*. You stay in it.
- Links to Wobbo show a picture when you share them in a chat. Shared lists, wall displays and invites have their own.
- Administrators can add a link to the sign-in page that goes back to a website, intranet or account page.

### Better

- *Plan my day* has a checkbox on the card, to complete a task right there.
- You get a notification when someone adds you to a project, or makes you its owner.
- Archiving a project and adding a pasted list can be undone.
- Search can show everything that it finds, and is faster on phones.
- Links in tasks to pages of your own server open right in the app.
- Choosing a new password asks in plain words whether someone else got in, and lists what it turns off.
- Android: a preview of your choices under *Appearance*, larger boards, and hold *Browse* to switch to another account.
- iOS: drag tasks to another section or day, put projects in order, and choose dates and waiting like in the other apps.
- iOS: a task shows what it waits for, and lists show more, such as descriptions and colors.
- iOS: much faster with many tasks.

### Fixed

- Spaces in the name of a task no longer get wider with a date or label in it.
- *Plan my day*: a card that you were swiping could disappear.
- Undo no longer takes back what someone else did meanwhile, such as in a project that you share.
- *Delete all* deletes all completed tasks, and not only the last 200.
- A new, empty database no longer makes the server delete backups of the one before.
- Guests and wall displays no longer get completed tasks of archived sections.
- Android and iOS: no more message that you're offline when something else changed at the same moment.
- Android: the description of a task is visible again while you type it.
- iOS: menus are readable with a dark background in the light theme, and tapping a reminder no longer closes the app.

And many smaller things in all apps.

### Good to know

- Upgrade the server before the phone apps.

## 0.1.2 (2027-01-01)

Mention tasks with `&`, wait for any task, 55 headers for projects, shared Todoist projects that come together by
themselves, and a first version of the iPhone app.

### New

- A first version of an [app for iPhones](docs/ios.md). It's being tested through TestFlight, and isn't in the App Store yet.
- Type `&` to [mention another task](docs/features.md#mentioning-tasks). It shows up with its current name, and a click
  opens it.
- Let a task [wait for any other task](docs/features.md#waiting-tasks-and-views), also in another project. Type
  `wait until` to pick a day or task from a list.
- **Bold**, *slanted* and ~~crossed out~~ text, `code` and links in the names of tasks.
- When several people sync the same Todoist project, they now share one project here. If you already have it twice, you
  can [merge them](docs/features.md#projects-that-you-share-there).
- Archive a section of a project, and bring it back later.
- Give a shared project a name and color that only you see. Owners can let others change them for everyone.
- 55 headers for projects, which you can find by name, and a picker with all emoji.
- Menus for projects, labels and pages: right-click them in the sidebar, or hold them in the Android app.
- *Plan my day*: swipe a task to the right for today, or to the left for tomorrow.
- A dark sidebar next to a light page, and your own colors for priorities and dates, under *Settings, Appearance*.

### Better

- *Today* and *Upcoming* leave out tasks that are assigned to others, and say how many. Show them under *View*.
- Folded sections and subtasks stay that way, and you can choose what is folded at first.
- While syncing, people are linked by themselves, so tasks are for the right person.
- The arrow keys go between the name and description of an open task.
- Android: hold the title of a section on a board to move it.
- API keys for importing expire after 15 minutes. This replaces the options for 30 minutes and an hour.

### Fixed

- No more white bars around the installed app in the dark theme, in Firefox on Android and on iPhones.
- No more line above the first task while dragging a section on a board.
- Android: the confetti after refreshing is no longer cut off.

### Good to know

- Upgrade the server before the Android app. Android apps that aren't updated show links in the names of tasks as plain
  text.

## 0.1.1 (2027-01-01)

Markdown in descriptions and comments, restoring backups from the web, widgets for Android, and a lot of polish.

**Upgrading is recommended for everyone**, as this also fixes security problems with syncing and API keys.

### New

- [Markdown](docs/features.md#text-with-markdown) in descriptions and comments.
- Android: widgets for your home screen, to check off tasks and add new ones.
- Android: reply to a comment from its notification, and share a list from another app as separate tasks.
- [Restore a backup](docs/backups.md#put-one-back) from the administration pages or with `wobbo restore`. It always backs
  up the current state first.
- Let people [confirm their email address](docs/email.md#confirm-email-addresses) with a link. This is off by default.
- API keys that expire after 30 minutes or an hour.
- Wobbo tells you when there is a new version, with a button to refresh.

### Better

- What you were typing is kept when you leave, reload or have to sign in again.
- *Undo* works in more places, such as after deleting a project, changing a date or dragging a task.
- Dialogs for tasks have the look of their project.
- Search also looks in the descriptions of completed tasks, and ignores accents.
- Android: boards fit your screen better, and messages follow your theme.
- Smoother animations, and landscapes that take less of your battery.
- Sync settings say why syncing waits, such as when the other server is in maintenance.
- With SQLite, nobody has to wait while a backup is made.

### Fixed

- Security: API keys for some projects could move tasks to other projects through syncing.
- Security: syncing could change comments of other people.
- Security: ending all other access to your account didn't stop syncing.
- Emails and reminders no longer get lost when the mail server refuses the password for a while.
- Selecting several tasks in a project didn't work on a phone.
- Dragging tasks is more reliable, with several at once and while scrolling on Android.
- Android: changes could get lost when the device was full.
- Android: using a template with an emoji, color or header failed.
- Android: tapping a description didn't let you change it.
- Many smaller fixes on phones, in lists for guests, on wall displays and for keyboard use.

### Good to know

- With SQLite there are now `wobbo.db-wal` and `wobbo.db-shm` files next to the database while the server runs. Use
  Wobbo's [backups](docs/backups.md) rather than copying only `wobbo.db`.

## 0.1.0 (2026-12-31)

The first release of Wobbo, a todo app for yourself, your household or your team, that you host yourself.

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
- An [Android app](docs/android.md). The APK is with this release.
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
