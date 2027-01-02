# Changelog

What changed in each version of Wobbo. Before you upgrade, [make a backup](docs/backups.md).

## Unreleased

### New

- Give a shared project a look that only you see, like you could with its name and color.
- Make someone else the owner of a project, under *Share*. You stay in it.
- You get a notification when someone adds you to a project, or makes you its owner.
- Demo mode, for a server that anyone can try: visitors open an account with examples in it, which is deleted after a day. See [Demo mode](docs/demo.md).
- Administrators can add a link to the sign-in page that goes back to a website, intranet or account page.

### Better

- Links in tasks to pages of your own server, such as *Plan my day*, open right in the app.
- Wobbo has a new color: a warm apricot, with softer cheeks. The app, website, emails and link previews go along with it.
- The green that you start with is warmer and softer, and so is the background that goes with it. *Apricot* is a new color to choose in the settings.
- Lists show the emoji of a project, and completed tasks keep the color of their priority, in all apps.
- With the keyboard, you go on where you were in more places, such as after undo, deleting from the details of a task, or hiding the sidebar. `z` undoes the last thing for a minute longer than its message.
- Links to Wobbo show a picture when you share them in a chat. Shared lists, wall displays and invites have their own, with their name in it.
- *Plan my day* has a checkbox on the card, to complete a task right there.
- Android: *Appearance* shows a preview of your choices at the top, that you can fold.
- *Add task* below a section on a board is larger, on Android and the web.
- Android: hold *Browse* to switch to another account.
- Android: the sections of a board use all of the height, also behind the button to add a task.
- Android and iOS: in *Plan my day*, the card lies over the landscape, like on the web.
- Android and iOS: opening a task marks its notifications as read, like on the web.
- Android: a second account on the same server is easier to add.
- A day before a date is understood too, as in `friday 9 jan`.
- Archiving a project can be undone.
- Without a connection, statistics and the count of today include what you just completed.
- Phones: search results show more of the name.
- Choosing a new password asks in plain words whether someone else got in, and lists what it turns off.
- Changing a template goes on from any device, and its tasks stay out of your lists there.
- Sharing a project says right below the field what is wrong with an address.
- Phones: messages no longer cover the name of an open task.
- `Ctrl A` selects all tasks on the page, once you selected one.
- Search can show everything that it finds, and adding a pasted list can be undone.
- Android: the keyboard comes back after choosing a date or priority for a new task, and *Add* stays visible when the phone is on its side.
- iOS: a task that waits for another one shows that at the top, and a tap opens the other task.
- iOS: the menu of a project starts with what you use most.
- iOS: a comment that you didn't send yet is kept, also when the app closes.
- iOS: what you choose with the buttons for a new task wins over what you typed, and the next task starts without it.
- iOS: undo deleting a project or reopening a task.
- iOS: dates and waiting have the same choices as in the other apps, such as the weekend and a last day for what repeats.
- iOS: a task shows what waits for it, and lists show descriptions and the colors of labels and projects.
- iOS: drag tasks to another section or day, go to the next task from an open one, and see the next two weeks at a glance in Upcoming.
- iOS: find a project by name when moving a task.
- iOS: put projects in order, merge a project that you have twice, and find or delete completed tasks.
- iOS: lists show who a task is for with a colored circle, like in the other apps.
- iOS: boards can show completed tasks, and announcements of the server are shown.
- iOS: archiving a project can be undone, and an archived project says so.
- iOS: a comment that you send scrolls into view, and there is more room while typing a description.
- iOS: much faster with many tasks, such as when changing pages, moving a lot of tasks at once or opening a board.
- Searching on a phone is faster with many tasks.
- iOS: a new project starts with typing its name, and copying something shows that it worked.

### Fixed

- Spaces in the name of a task no longer get wider while you edit it, or when it has a date or label in it.
- iOS: a task that was checked off in a widget without a connection could stay open.
- Undoing something while offline no longer takes back what someone else did for real, and you hear about it when a task that you completed got another date.
- Signing in again from a phone says so when the browser is signed in as someone else.
- A new, empty database no longer makes the server delete backups of the one before.
- Importing a file no longer changes links in tasks and comments that were there already.
- *Done* on a notification in the browser says so when the task got another date.
- Phones: screen readers say more, such as priorities, the next task in *Plan my day*, and what is in a field. On Android they can also put tasks and projects in order.
- iOS: tapping a reminder no longer closes the app.
- iOS: reminders are planned when you allow notifications later on.
- iOS: adding a task from a list widget uses its list and account, and widgets follow the theme that you chose in the app.
- iOS: messages at the bottom no longer stay when they follow each other.
- The history of a shared project shows what changed when someone deleted their account.
- Android and iOS: choosing a new password no longer signs out the app itself.
- Android and iOS: changing your email address says so when you still have to confirm it.
- A task that repeats until a day no longer stops after once when you move it past that day.
- Phones: tapping twice to close a task no longer opens what is below it.
- Android: in *Plan my day*, the label on a card that you swipe is no longer cut off.
- Planning your day: a card that you were swiping could disappear when something got in between, such as a screenshot.
- Undoing a completed repeating task makes tasks wait for it again, also in projects that you aren't in.
- Undoing *Stop waiting* works for a task in a project that you aren't in.
- Merging a project that you have twice leaves archived sections in the archive, keeps the name and look of your own, and needs a recent sync of your own.
- *Delete all* deletes all completed tasks, and not only the last 200.
- Undoing a repeating task keeps what someone else completed after it.
- A template that you are changing no longer goes to another account while syncing, and you can keep it as a project when the template is gone.
- Importing a file again leaves tasks alone that you stopped waiting with.
- Deleting and restoring many tasks at once is faster.
- Links to other tasks go to the copy after using a template, copying a task, importing or merging, and importing keeps waiting for tasks in other projects.
- Typing `#`, `/` or `+` works when two projects, sections or people have the same name.
- The `z` key right after completing a task undoes that one, and not the one before.
- Changing a project or its look only saves what you changed, and no longer takes back what someone else did meanwhile.
- Renaming a shared label keeps the color and favorite that others chose for it.
- Administrators can no longer lock everyone out with a very low number of requests per minute.
- An open task that someone else completes or deletes no longer disappears without a word.
- Guests keep what they are typing when the link gets a password or changes.
- *Only for me* and *For everyone* keep the name and color that you just chose.
- High contrast: recognized words, chores and the dots of *Plan my day* are visible.
- Long names and words no longer run off the screen on a phone.
- Administration counts projects that are shared with someone as theirs too.
- Guests and wall displays no longer get completed tasks of archived sections.
- Android and iOS: sharing, saving your name and other things that need the server no longer say that you're offline when something else changed at the same moment.
- Android: the description of a task is visible again while you type it. In 0.1.2 it had no height.
- Android: sending a new task with the keyboard uses the date, priority and project that you chose with the buttons.
- Android: *View*, sharing and archived sections show a change right away, and choices no longer undo each other.
- Android: messages no longer cover the field for a comment.
- Android: after changing the look for everyone, *Undo* could lose your own picture.
- iOS: menus are readable with a dark background in the light theme.
- iOS: the hourglass of a waiting task no longer has a black background, and suggested dates are written like the others.
- iOS: tapping a task twice in a widget could complete the next time of it too.
- iOS: a time with digits such as ٥ could close the app.
- iOS: leaving a name or description that you only looked at could take back what someone else changed.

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
