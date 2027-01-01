# Changelog

What changed in each version of Wobbo. Before you upgrade, [make a backup](docs/backups.md).

## 0.1.1 (2027-01-01)

Widgets for Android, Markdown in descriptions and comments, backups that you can restore from the web, and a lot of
polish and fixes.

Upgrading is recommended for everyone, as this also fixes a few security problems: API keys for some projects could move
tasks to others through syncing, syncing could change comments of other people, and it went on after ending all other
access to your account.

### New

- [Markdown](docs/features.md#text-with-markdown) in descriptions and comments: titles, bold, quotes, code, links and
  more. `Ctrl B` and `Ctrl I` work too, and pasting an address over a few words makes those a link.
- *Undo* after deleting a project.
- Open tasks, new tasks and other dialogs have the background of their project.
- *Notifications* in the search, or press `g` then `n`.
- API keys that expire after 30 minutes or an hour. Importing from another Wobbo suggests the last one.
- Wobbo says so when there is a new version while you are using it, with a button to refresh.
- Android: widgets for your home screen, to check off what is for today or on any list that you choose, and to add a
  task. Hold the icon of the app to add a task, search or go to today.
- [Put back a backup](docs/backups.md#put-one-back) from the administration pages, or with `wobbo restore`, while the
  server runs. A new backup of the current state is always made first.
- Let people [confirm their email address](docs/email.md#confirm-email-addresses) with a link, for a new account and when
  they change it. Turn it on with `WOBBO_VERIFY_EMAIL` or in the settings for administrators.
- Administrators see it when `WOBBO_SECRET_KEY` is missing on a server that needs it.

### Better

- Nobody waits for a backup with SQLite anymore. The database has `wobbo.db-wal` and `wobbo.db-shm` next to it while the
  server runs.
- A wall display has a time zone of its own, so it stays right while you travel.
- A wall display waits until the server has the new version, before it shows that by itself.
- Who only uses single sign-on signs in there again before choosing a first password.
- Snow, fireworks and leaves are there from the start, and take less of your battery.
- The mascot moves smoothly from one mood to the next.
- *Escape* closes the form for a new task on a board, wherever you clicked in it.
- What you were typing isn't lost when you go to another page, load the page again, have to sign in again, or someone
  else completes the task meanwhile. That includes what you chose with the buttons.
- Signing in continues at the page of the link that you opened.
- Searching completed tasks finds words in their description too, in any order and without typing accents.
- Guests can copy what they typed when it can't be saved, such as because the task was deleted.
- Guests are asked first when they close a task with changes that aren't saved.
- Pasting a list of more than 500 lines tells how many didn't fit.
- Android: columns of a board are wider, and stop at the side of the screen.
- When the other server of a [sync](docs/features.md#keep-in-sync-with-another-app) is in maintenance, or an administrator
  turned off syncing there, the settings say which one, and when Wobbo tries again.
- Android: messages have the colors of your theme.
- Android: the face that you pull down to refresh shows when that worked. Settings can't be pulled down anymore, as that
  did nothing for them.
- Android: a half-typed task, comment or name is still there after Android closed the app in the background,
  along with the date and everything else that you chose for it.
- Android: links in the name of a task are below it, to open them.
- Android: boards fit on a phone on its side.
- Android: headings, buttons and dates fit on a small phone with large text.
- Android: TalkBack says what is chosen in menus, and whether a task is done.
- After copying SQLite to PostgreSQL, Wobbo says how to keep the keys for syncing. The steps in the
  [guide](docs/server.md#change-to-another-database) have it too.
- A description with links has a pencil to change it, as tapping a link opens that.
- Checkboxes, colors and other small things are easier to tap on a phone.
- Notifications show a comment without the signs of its Markdown.
- *Find a project* puts the same name first and ignores accents, and `Enter` in *Find someone* picks the first.
- Android: go to the previous or next task of a list, *Add task above*, an end date for what repeats, and dragging one
  of several selected tasks moves all of them.
- Android: sharing a list from another app adds separate tasks, and *Add to Wobbo* is in the menu of selected text.
- Android: *More* has everything that you can do with a task when you select just one, such as *Duplicate*.
- Android: reply to a comment from its notification, and tap the tab that is open to go back to the top.
- Android: lists stay where you were when going back from a task, and a comment that you send comes into view.
- *Go to project* in the menu of an open task, and the project of a completed task is a link.
- The search shows the date of tasks.
- *Undo* after changing the date of an open task, dragging a task to another day or group, and changing the labels of
  selected tasks. `z` works in an open task too.
- On a phone, *More actions* for selected tasks can assign them or let them wait, among other things.
- Tasks that repeat say when they were last done, when you open them.
- Dragging a task in a project that is sorted says why it goes back, with a button to sort by hand.
- *Open* after restoring a task from the trash.
- A list that a guest pastes becomes separate tasks.
- Going back to a page continues where you had scrolled to.
- A wall display says that all is done for today after the last chore, also when that comes back another day.
- Finding labels, projects and people ignores accents, while typing a task and in lists to choose from.

### Fixed

- On a phone, tapping a second task in a project to select it opened that task.
- On a phone, going back from a project that you tapped in the menu took two times.
- On a phone, tapping next to a menu only closes that. It could also open or complete the task below your finger, or
  close the form that you were filling in.
- On a phone, the menu closes when you tap the page that is open already.
- On a phone, a task or project that you were dragging could stay on the screen when the phone showed a menu of its own.
- On a phone, *Statistics* shows the day that you tapped, rather than the last one.
- What guests typed without a connection can be copied when the link ended meanwhile, and all of it when several tasks
  are refused.
- Lists for guests stay up to date after changing from Wi-Fi to mobile data or waking up a laptop.
- `in an hour` on a guest link is right when whoever shared it is in another time zone.
- Long words in a list for guests made the page wider than a small phone.
- A wall display with hundreds of tasks no longer keeps a slow tablet busy, and asks less often when live updates are
  blocked.
- A date typed under *Wait until…* was lost after clicking in an empty part of that menu.
- Dragging several selected tasks in a project left them selected.
- Adding `every 5 jan` to a task that had a date repeated it on that date instead.
- Continuing with an unfinished task: a pasted list stays a list, and a task for today is for today the next day too.
- *Plan my day*: changing how often a chore repeats under *Later* did nothing when its date was today.
- Ctrl B and Ctrl I over several lines or a whole list item showed stars instead of bold or italic text.
- A very long line in a pasted list no longer replaces the description.
- On an iPhone, the keyboard covered messages, suggestions, and the form to change a task for guests. Fields no longer
  zoom in with the phone on its side.
- With a finger on a laptop, tapping the end of a completed task deleted it, as an invisible button was there.
- Another page opened halfway when you had scrolled down on the one before.
- On a phone, messages covered the buttons for selected tasks, and those at the top of an open task.
- A section kept changing its size while dragging it over a board.
- The form of *Add task above* had two borders on a board.
- Signing in on a phone on its side shows the form right away, next to the view.
- Signing out also clears what still arrived at that moment from the device.
- Links to a page of the settings that doesn't exist mark the page that opens.
- Holding `E`, `X` or `Delete` a moment too long did that to several tasks.
- Android: tapping a description to change it didn't let you type there.
- Android: tapping the name of a task, or a line of text, could open a link that is above or below it.
- Android: a task dropped above all others of a project went back to its old section when none was there.
- Android: what you were typing is removed from the device too when you sign out.
- Android: a comment no longer replaces the reminder, or an earlier comment, of the same task.
- Android: an export that failed no longer leaves an empty file.
- Android: *Sign in again* did nothing for a server without HTTPS.
- Android: changes were lost, and the app closed, when the device was full. Now they're sent while the app is open.
- Android: a full device could send the same change again and again, and hold up the ones after it.
- Android: using or changing a template of a project with an emoji, color or header failed.
- Android: changes to a template that became too big for the server were lost, rather than refused.
- Android: *Keep as one* left out the title of a list that was shared from another app.
- Android: the description is kept when the name of a new task is very long.
- Android: removing an account on a full device closed the app, and being signed out there didn't ask to sign in again.
- Android: a server that gets HTTPS keeps your account in the app, and the changes that weren't sent yet.
- Android: changes in another account than the open one are sent as soon as there is a connection.
- Android: an open app stays up to date behind a proxy that blocks live updates.
- Android: what you shared is still added when Android closes the app while you sign in.
- Android: names with accents and emoji are in the same order as on the web.
- *Activity* showed nothing after choosing a person and then a project without them.
- `every month` on a task with a date keeps that date, and repeats on that day.
- Picking a time in a list that is sorted by time closed the picker halfway.
- Dragging a selection of tasks to another day, or within a project without sections, moves all of them.
- `Alt ↑` and `Alt ↓` skip completed subtasks that aren't shown.
- *Enter* to pick characters, such as in Japanese, no longer opens a search result.
- Closing the import while it was busy hid how it went.
- Switches for guest links, webhooks and email, and who is who in syncing, no longer show a change that wasn't saved.
- New backup codes can't be closed by accident before you saved them.
- Wobbo didn't open in a browser without room to store anything, or that doesn't allow it.
- Clicking twice to create an API key, webhook, display or invite makes only one.
- Webhooks and wall displays keep the archived projects that were chosen for them, and can be changed after you left
  one.
- What someone else didn't send yet when their sync stops isn't lost for a shared project.
- Syncing a shared project goes on when whoever synced it first leaves, pauses or has to sign in again.
- Syncing follows a section that is moved to another project in Todoist.
- API keys for some projects could move tasks to other projects of the same person, through syncing.
- Emails about comments, assigned tasks and problems wait for up to a day when the mail server doesn't accept the
  password, and reminders for up to an hour, instead of getting lost right away.
- Single sign-on works with providers that send `email_verified` as text, such as AWS Cognito. Connecting it no longer
  lists your browser twice.
- Assigning a task while you were offline tells the other person about it, however long that takes to arrive.
- Changing your password no longer stops reminders in the browser that you did it in.
- Notifications are marked as read when a guest completes the task, or someone completes what it's part of.
- Administrators get a notification on their devices for each problem, rather than only for the last one.
- Taking turns skips only the person whose account is disabled, not also the next one.
- Pages of the administration load by themselves once the connection is back.
- Renaming a label also counts for wall displays of others in the project, unless that would show them more than the
  tasks of that project.
- Webhooks for a project hear about a task that leaves it in a large import.
- With SQLite, making a backup of a large database on a slow disk could give errors.
- The steps to put back an SQLite backup in a container moved the key away that decrypts the keys of other apps. The
  [new ones](docs/backups.md#sqlite) leave it.
- A notification opens the task, also when it was added while the page was in the background.
- Clicking the name of a setting under *Administration* could reset it, and screen readers didn't say which one it was.
- A long announcement is kept when it can't be saved, with a button to try again.
- Renaming a label to one that you have says that it joins them, and keeps the color of that one.
- The keyboard goes on with the next one after deleting an API key, webhook, invite, display or task from the trash.
- Sharing with two people quickly after each other lost the second address.
- Making a new secret for a webhook closed the form without saving other changes.
- Changes to a template that got too large were lost along with its project.
- Canceling an import or the setup of syncing really stops it.
- *Sync now* did nothing when another sync was just finishing.
- Typing the last day of a repeating task briefly saved a day in the year 2.
- Creating a label that you have already no longer resets its color.
- Keys are for the open task after changing its name, rather than for the page behind it. On *Plan my day* that gave it
  another date.
- The project and labels that you pick for a new task win over those that you typed.
- *Undo* takes back all steps of picking a date for several tasks, such as a day, a time and a repeat.
- Long project names leave room for the task in the search and in completed tasks.
- The keyboard goes on at the next task after completing one with subtasks, or giving it another date or priority.
- A list that is pasted into *Add task above* goes above that task.
- Selecting with `Shift` takes the tasks between both clicks, also when a task is on the page twice.
- Tasks that wait keep their place in the list when others are moved.
- Opening a completed task without a connection said that it was deleted.
- What you typed to find a completed task was replaced after opening one from the search.
- Older notifications stay in view when a new one arrives.
- Changing templates in two tabs at once mixed up which project was for which. When the template is gone, its project
  says so.
- Lists for guests know which day it is when they stay open without a connection.
- The date picker understands `weekly` and the like by itself.
- Android: dragging a task on a board now scrolls the column, and lands where you let go after scrolling. Holding a task
  still, to select it, could also open it.
- Android: *Description* goes on typing there right away.
- Android: names of tasks are next to the middle of their circle, with any size of text.
- Android: lists and forms use all of the room above the keyboard.
- Android: the clock and other icons at the top can be read on *Plan my day*, also in the light theme.
- Android: on tablets, and phones on their side, lists aren't wider than is comfortable to read, and *Plan my day*
  leaves room for the task.
- Android: signing in works with a phone on its side, also with the keyboard open.
- Android: small icons grow along with large text.
- Android: a reminder for something that is due soon wasn't shown when it was too late to tell in advance.
- Android: *Done* on a reminder works for tasks that the app didn't load yet, and says so when your server can't be
  reached.
- Android: reminders go away once the task is done, also right after they were shown.
- Android: *In an hour* doesn't remind of a task that was done or moved to another day since.
- Android: reminders by email or through your server follow the time zone of your phone.
- Android: the app goes to the next day at midnight, and when it was open all night.
- Android: *Plan my day* waits for the latest tasks before it finishes.
- Android: changing the name of a task could turn a word like “friday” that was there before into a date.
- Android: sharing something to the app no longer replaces a task that you were still typing.
- Android: *Remove this account* warns about changes that aren't sent yet.
- Android: a notification, or something that is shared to the app, opens when a link to an unknown server was left open.
- Android: typing the name of a project, section or person with an `İ` closed the app.
- Android: *Continue* didn't work anymore after going back while it was looking for your server.
- Android: opening a notification closes what was open on top of the page.
- Android: search results start at the top after correcting a typo.
- Android: the clock and other icons of the phone can be read with a background of your own.
- Android: *Plan my day* starts over on a new day when it was still open.
- Ending all other access while changing your password also stops syncing, removes invites and turns off your guest
  links. You can now choose it with a link for a new password too.
- Syncing changed comments of others when they were changed on the other server, and let members rename a project of
  someone else.
- Sync messages with a huge number of parts could use up the memory of the server, or keep others waiting.
- Connecting single sign-on can't be finished anymore after the password changed.
- *Wait until…* on several selected tasks hid only one of them, and typing a date there could apply twice.
- `Enter` in an empty *Find a project* took a task out of its section.
- Deleting a section always asks first, and says that completed tasks in it go to the trash too.
- On a guest link, choosing another name than that of your account works without *Done*, and times like `in an hour`
  count from now on a page that stays open.
- The keyboard goes on near where it was after adding or deleting a section, and in the appearance settings.
- Android: tasks can be dragged to a day or section without any tasks.
- Android: *Done* in an empty *Find a project* moved the task, errors in a long sheet could be out of sight, tapping
  twice quickly could do something twice, and a comment you were editing was lost when Android ended the app.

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
