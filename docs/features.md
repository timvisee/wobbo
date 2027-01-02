# Features

- [Adding tasks](#adding-tasks)
- [Tasks](#tasks)
- [Projects](#projects)
- [Sharing](#sharing)
- [Pages](#pages)
- [Plan my day](#plan-my-day)
- [Chores](#chores)
- [Waiting tasks and views](#waiting-tasks-and-views)
- [Templates](#templates)
- [Guest links](#guest-links)
- [Wall display](#wall-display)
- [Notifications](#notifications)
- [Reminders and calendar](#reminders-and-calendar)
- [Activity](#activity)
- [Import and export](#import-and-export)
- [Keep in sync with another app](#keep-in-sync-with-another-app)
- [Turn features off](#turn-features-off)
- [Your own look](#your-own-look)
- [Two-step sign-in](#two-step-sign-in)
- [On a phone](#on-a-phone)
- [Keyboard and mouse](#keyboard-and-mouse)

## Adding tasks

Press `q`, and type everything in one line:

```
Pay rent every 1st 9:00 #Home @money p1
```

Words that are recognized light up. Click one to turn it back into plain text. If
there are several dates, the last one counts. This also works when changing the
name of a task.

| Type | For |
| --- | --- |
| `today`, `tomorrow 17:00`, `next friday`, `5 jan`, `5-1-2027`, `in 2 weeks` | Date and time. In numbers, the day comes first. |
| `tonight`, `tomorrow noon`, `in an hour`, `next weekend`, `end of month` | Also a date, some with a time |
| `every day`, `every 2 weeks on mon`, `every workday`, `every last day`, `every 15th apr` | Repeat |
| `every first monday`, `every 2nd friday`, `on the last friday of every month` | A weekday of the month. `every second friday` is every other Friday. |
| `every evening at 8`, `every sunday morning` | Mornings and evenings tell which 8 o'clock it is |
| `every 5th day` | The 5th of every month. For every five days, type `every 5 days`. |
| `every! 3 days` | Repeat, counting from when you complete it |
| `every day until 8 oct`, `every monday ending 2027-07-01` | Repeat up to that day. Completing the last one is final. |
| `every ~2 weeks`, `about every month` | Repeat roughly, see [Chores](#chores) |
| `wait until monday` | Hide it until then, see [Waiting tasks](#waiting-tasks-and-views) |
| `wait until &task` | Hide it until that other task is done |
| `&task` | Mention another task, see [Mentioning tasks](#mentioning-tasks) |
| `#project`, `/section` | Where it goes |
| `@label` | Label |
| `+name` | Assign it to someone |
| `p1`, `p2`, `p3` | Priority, `p1` is the most urgent |

[Dates, times and repeats](dates.md) has the full list of what you can type about time.

Paste several lines to add a task for each, up to 500 at once. If you close the window by accident, go to
another page or load the page again, *Continue* brings back what you typed and chose.

## Tasks

- **Subtasks** go up to five levels deep.
- **Comments** and a description, in which links and [Markdown](#text-with-markdown) work. You can change and delete
  your own comments.
- **Previous and next**: the arrows at the top of an open task, or `k` and `j`, go through the tasks of
  the page behind it.
- **Labels** have a color, and can be a favorite. Change them under *Settings,
  Labels*. Colors and favorites are personal. Renaming or deleting one counts for
  everyone in your shared projects. Renaming one to a label that you have already puts them together, which
  can't be undone.
  The sidebar lists those with open tasks, and the others under *Show unused*.
- **Right-click** a project or label in the sidebar to rename, share, archive or delete it, or use the ⋯ that appears when you point at it.
  *Inbox*, *Today*, *Upcoming* and *Trash* have a menu as well, such as to plan your day, and so do sections of a project.
- **Folding:** each device remembers which sections and subtasks you folded in lists. What is folded at first is under *Settings,
  Appearance*.
- **Undo** is in the message after completing, reopening, deleting and most other changes. For a project that you
  delete that's the only way to get it back, as those don't go to the trash.
- **Trash** keeps deleted tasks for 30 days, unless the administrator chose otherwise.
- The **⋯ menu** of an open task can go to its project, copy a link to it, duplicate it, or turn a
  subtask into a task of its own.

### Mentioning tasks

Type `&` and the start of a name to refer to another task, in the name of a task, a description or a comment.
Pick one from the list, and it becomes a link that opens that task. The link shows the name that the task has now, and
is crossed out when it's done. While you edit the name of a task, you see `&` and the name again. Once the
other task is deleted, its name in that of a task is just text. So is an `&` within a word or with a space after it. Notifications, calendars and wall
displays show only the name.

## Projects

Show a project as a **list** or **board**. Sections divide it, and are the columns
of the board. Drag tasks and sections to move them, on a touch screen after holding a task
for a moment. Drop a task on a project in the sidebar to move it there, from a project or *Upcoming*. When it's one of several
selected tasks, all of them come along. *Move to* on a task
and the menu of a section do that without dragging. That menu also adds a section in front of it. The menu of a task adds others above it, in lists that you put in order yourself. Projects can be a favorite,
and be archived when you're done with them.

*Archive* in the menu of a section puts only that section away. Its tasks no longer show up on other pages, in reminders
or for guests. *Show archived sections* at the bottom of the project has them, to look at or bring back.

### Text with Markdown

Descriptions and comments can have all of this. The name of a task can have what works within a line: bold, slanted and
crossed out text, code and links.

| Type | For |
| --- | --- |
| `- ` or `1. ` before a line | A list. *Enter* starts the next item, and two spaces before it put it below another. |
| `- [ ] ` before a line | Boxes that you can check off |
| `# `, `## ` or `### ` before a line | Titles |
| `> ` before a line | A quote |
| `**bold**`, `*italic*`, `~~gone~~` | **Bold**, *italic* and ~~crossed out~~ words |
| `` `code` ``, or lines between ` ``` ` | Code, which is shown as it is |
| `[name](https://example.com)` | A link with a name. Other addresses are links by themselves. |
| `---` | A line |

A picture becomes a link. Anything else, such as tables, stays as you typed it. Put a `\` before a sign to keep that as it is too.

On the website, `Ctrl B` and `Ctrl I` make what you selected bold or italic, and pasting an address over a few words
makes those a link.

### The look of a project

Choose *Look…* in the menu of a project, to give it a background,
a drawing or picture at the top, and an emoji. Tasks that you open from it have the same background.
In a shared project you choose whether it's for everyone or only for you.
*More* next to the headers shows all 55 drawings of places, themes and patterns, which you can search by what they are about.
You can turn this off for yourself in the settings.

Pictures are made smaller in the browser, which also removes details such as
where they were taken. They are stored in the database, so they are part of its
backups. Exports have them too, templates have the look without the picture.

## Sharing

Click *Share* in a project to add someone who has an account, or to create an
invite link. You choose how long a link works, and how many times. Someone who
follows it joins the project. Without an account they can create one first, if an administrator
made the link or everyone can sign up.
People from your other projects are suggested, so adding them takes one click.

Everyone in a project can change its tasks and sections. Only the owner can share or delete it.

**Another owner:** under *Share*, open the menu next to someone in the project and choose *Make owner*. You stay in the project, and they get a notification.
Guest links and invite links keep working, and are up to the new owner. Only they can make you the owner again.

**Name, color and look:** with *Edit* and *Look* in the menu of a project, everyone can give it a name, color and look that only they see.
The owner can also turn on *Others can change the name, color and look* under *Edit*. Then everyone can change those for the whole project.

Changes show up for everyone right away. For people without
an account there are [guest links](#guest-links).

## Pages

- **Inbox**: tasks without a project. Only you see it.
- **Today**: what is overdue, what is for today, and chores that it's a good time for.
  During the first week it suggests how to start, until there is something for today or you hide that.
  *Move to today* does that for everything overdue at once, and can be undone. It leaves tasks that are assigned to others alone, unless there are only those.
- **Upcoming**: the days ahead, and below those what comes later. Long lists start short, with a button to show the rest.
  Both leave out tasks that are assigned to others, also from the count in the sidebar, and say at the bottom how many. Click that, or turn on *Show tasks of others* under *View*, to list those too. Tasks that nobody is assigned to stay.
- **Assigned to me**, **Waiting**, **Completed** and **Trash**
- **Statistics**: completed tasks by day, week, month and project, with a daily goal
  and a streak.
- **Search** (`/`) finds tasks, projects, labels, templates and settings, also without typing accents.
  It starts things too, such as a new project or dark mode, and continues in the names and descriptions of
  completed tasks.

## Plan my day

Open it with the sun on Today, or press `g` then `p`. It shows what is overdue, what is due today and a few suggestions, one at a time: do it today, tomorrow, another day, or let it go. Repeating tasks can skip a turn instead. Dots show how full the day gets next to what you usually finish, once there are two weeks of history. On a touch screen or with a mouse you can also swipe the task: to the right for today, and to the left for tomorrow. You end with a list to put in order, and Today keeps that order for the day.

Only your own tasks come up: those assigned to you, and unassigned ones in projects that you own. The suggestion on Today can be turned off in the settings.

## Chores

- **Roughly every so often:** add `Clean the oven every ~2 weeks`, or `about every
  month`. Today shows it under "Good time for", at first right away unless you give it
  a date. Once done, it stays out of the way until it's about time again. It's never overdue, and
  doing it starts over from that day. It comes back a quarter of the period
  before its date, so about four days for two weeks.
- **Taking turns:** open a task in a shared project, click the assignee and
  choose *Take turns*. If it doesn't repeat yet, you pick how often it should. Completing the task passes it on to the next person,
  whoever completed it. *Skip my turn* only passes it on.
- **No next time:** *Complete for good*, in the menu of a repeating task, completes it
  without repeating it again.

## Waiting tasks and views

Hide a task until it matters: choose **Wait until…** in its menu, or type
`wait until monday` in its name. After `wait until` you can also pick a day or another task from a list. It can wait for a day,
for any other task that you can see, or both, and comes back by itself. Each page mentions how many
tasks are waiting, and search still finds them. **Waiting** in the sidebar lists
all of them, and a task shows which others wait for it. A repeating task hides again
for as long before its next date. Anything that waits for a repeating task
comes back when that is completed once.

In a shared project, a task can wait for one in a project that others don't have access to. It's hidden for them too.
They only see that it waits for *a task in another project*, without its name, and can still stop it from waiting.

**View**, at the top of a page, sorts and groups tasks and shows those that wait. In a project it can show
completed tasks too. This is personal, and the same on all of your devices.

## Templates

Choose *Save as template* in the menu of a project or task to use it again later,
such as a packing list. Dates count from a day you pick, for example the day you
leave, and move along when you use the template for another day. Use one with the
button next to *Add task*, from the search or when adding a project, or under *Settings, Templates*, where you can also change them.
Changing one opens it as a project, until you save it. You can go on with that on another device, and its tasks stay
out of *Today* and your reminders.
There are a few examples to start from. Templates are personal, and are part of
an export of your account.

## Guest links

The owner of a project can create links under *Share*, *Guest links* that work without an account. For each link you choose whether people can see, add, check off and change tasks, and delete those that are checked off, and whether those are shown at all. What they delete goes to your trash. A link that only allows adding is a drop box, which reveals nothing that exists. Links can have a password and an expiry date, and can be turned off or changed later.

Copy the link, or show it as a QR code to scan with a phone. The code is drawn in the browser, so no other service gets to know the link.

After opening it once, the page also opens without a connection, for a shop without reception. What someone adds or checks off there is kept on their phone and sent later. This needs HTTPS. The list stays on the phone until the link stops working.

On a large screen, a guest can let the page fill it, with sections side by side. Their browser remembers that.

In a chat, the link shows a picture with the name of the project, or of the link itself if guests can't see the list. With a password, it shows no name.

Guests never see who is in a project, comments, or anything in other projects. A link stops working when the project is archived or deleted, or when the account of its owner is disabled. Tasks that guests add say so, and what they check off doesn't count in anyone's statistics. Someone who is signed in to the same browser does things under their account instead, unless they choose another name. The link still decides on what they can do. Use HTTPS, as anyone who can read along would learn the link.

## Wall display

Turn a tablet in the kitchen into an overview of who does what today. Create a display under *Settings, Your data* and open its link on the screen, by scanning the QR code or typing it over. It shows what is overdue, what is for today and the days ahead, for the projects you choose. Columns can stand for people, projects, labels or priorities, or everything can be in one list. A display can also be limited to tasks with one of the labels you choose. The screen then gets nothing about other tasks. The text is as large as fits, and people with more to do get more space. When there is a lot, what is done is left out first. It can't change anything, follows along live, and recovers by itself when the server or wifi was gone. A new version of Wobbo shows up by itself too. It has a time zone of its own, so it stays right while you travel. Anyone who has the link can see these tasks.

Browsers only let the page keep the screen on with HTTPS. Otherwise, change that in the settings of the tablet.

## Notifications

The bell at the top of the sidebar shows how many notifications you haven't read. They are there for everyone,
without setting anything up:

- someone assigns a task to you, or it's your turn;
- someone comments on a task that is assigned to you, or that you added;
- a task with a time is due;
- someone joins a project of yours;
- someone adds you to a project, or makes you its owner.

Choose one to open the task or project. That marks it as read, just like opening the task in another way, completing it or moving
it to another date. A comment stays unread until you open its task. This is the same on all your devices. Notifications are removed after 90 days, and when their task is deleted.

To also know about these while Wobbo is closed, turn on reminders.

## Reminders and calendar

Get a reminder when a task with a time is due, also while Wobbo is closed. You choose
how under *Reminders* in the settings, and can use more than one way:

- **On this device** gives notifications in the browser, or in the app if you installed it. Turn it on for every device that should have them. This needs HTTPS. On an iPhone or iPad, add Wobbo to the home screen first and turn it on there. Without HTTPS, or in a browser that doesn't support this, reminders only show up while Wobbo is open. Signing out stops them.
- **[ntfy](https://ntfy.sh)** is a free app for phones and computers, and works without HTTPS. Enter the address of a topic on your own ntfy server or a public one, and subscribe to the same topic in the app. Anyone who knows the name of a topic can read along, and so can the server that it is on, so pick a name that can't be guessed or use an access token.
- **By email** goes to the address of your account. This is available when the server can [send email](email.md). What isn't urgent waits a minute, so that you get fewer of them.

You're reminded of tasks that are assigned to you, and of those without a person in your own
and shared projects. Not of tasks that are waiting. This is at the time itself, or up to a day before,
as you choose. A task that you add when it's too late for that still gives a reminder at the time itself.

Turn on *My day starts* to get an overview in the morning, or at any other time that you choose. It has
what is due today and what is overdue, and isn't sent when there is nothing to do. The email has a button to plan
your day, unless you did that already or turned *Plan my day* off.

In most browsers and in the apps a reminder has buttons, which also work while Wobbo is closed. *Done* completes the task, and
*In an hour* reminds you again without changing it. The website can't show these in Safari, or on iPhones and iPads.

You can also be told when someone else assigns a task to
you, and when someone comments on a task that is assigned to you or that you added. When a lot happens at once you get one
notification for all of it. A reminder that can't be delivered within an hour is skipped.

Notifications in browsers go through a service of the browser's maker, which can't read them. A public ntfy server
and your email provider can: they get the name of the task, its time and project, or the text of the comment.
Emails also have the description and priority of the task.

The calendar feed is a link for apps that can subscribe to a calendar. Anyone
with the link can see your tasks with a date, so create a new one if it leaks.
Most apps check for changes every few hours.

## Activity

*Activity*, at the bottom of a task, shows who added, changed and completed it, and
when. *Activity* in the menu under your name has that for all your projects, and
in the menu of a project for just that one. Edits that follow each other are
shown as one, and so is doing the same with more than three tasks in a row. Undoing something right away leaves nothing behind.

You only see what happened in projects that you are a member of. It's kept for a
year, and goes away with tasks that are deleted for good. For tasks from before
this existed, it starts with what was known: when they were added, commented on
and completed.

## Import and export

Open *Settings, Your data*. You see what was found before anything is added, and what couldn't be understood.

Another button gets everything from the account that you have at another app, through its API. The page has a
link to where you find the token for that. Choose whether to include completed tasks, archived projects, comments
and labels, and then which projects. Your browser gets everything straight from the other app, so the
token is never sent to the server that Wobbo runs on, and it's forgotten once everything is loaded.

*From another Wobbo* gets everything from another server. Enter its address, and follow the link to make an API key
there. The form is filled in already: the key can only read, and expires after 15 minutes. With a key for only some
projects, you get just those. The server that you import to gets everything from the other one, and doesn't keep the key.

*From Google Tasks* explains how to get a file with all your lists from Google Takeout, including completed tasks and
subtasks. Google leaves out times, and how often tasks repeat.

*Choose files* works with these:

- **JSON**, an export of Wobbo, such as from another server, or the data of another app from its API
- **ZIP**, a backup of another app with a file for every project, or a full export of your data with
  files such as `items.json` and `projects.json`
- **CSV**, a project with `TYPE`, `CONTENT`, `DESCRIPTION`, `PRIORITY`, `INDENT`,
  `DATE` and `DATE_LANG` columns, or any table with a header. Columns with common names are
  recognized, such as Title, Notes, Due date, Priority, Tags, Project, Section, Parent and Completed.
- **ICS**, a calendar file with tasks (`VTODO`), with subtasks, repeats and categories
- **Markdown or text**, a checklist with `- [ ] task` and `- [x] done`. Indent for subtasks, headings
  become sections. Without a list, every line is a task.

Dates have to be in English or in numbers. Others are kept in the description, just like ways to repeat
that aren't possible here. In dates such as `05/01/2027`, other dates in the file have to tell whether
the day or month is first.

To find everything again after importing, choose *Add labels to all new tasks* and pick them, or make a new one.

Completed tasks stay completed, with the day that you completed them when the file has it. Many
backups leave them out, so choose a full export of your data if the other app has one.

You can import the same again, such as a newer backup. Wobbo recognizes projects that you imported before,
or that have the same name and tasks, and only adds tasks that aren't there yet. Tasks that were completed
since are completed here too. Everything else stays as it is, also what you changed, and what you deleted doesn't
come back. Tasks are recognized by their ID if the file has those, and otherwise by their name. So one that got
another name in the other app is added as a new task. You see beforehand how many are new.

So you can use both for a while, and import now and then. It only goes one way. If tasks changed in the other app,
choose *Also update tasks that are here already* to bring that along:

- A new name, description, priority, date or repeat replaces what is here. What didn't change there since the last
  import stays as you made it here.
- Labels that were added there are added here. Those that were removed stay.
- Tasks that moved to another section, parent or project move here too, unless you moved them to another project here.
  Recognizing them in another project only works with the ID of an account or a full export.
- Tasks that were opened again are open here again.

Without it, these tasks stay as they are, and one that moved to another project isn't added again. New comments on tasks that
are here already never come along, and neither does removing a task.

The other way around, *Your data* also has a download of everything you have, as JSON. In another
server that brings back your projects with their look and picture, sections, tasks, comments, completed tasks,
labels, templates and settings. These don't come along:

- People. Who had to do a task or takes turns is in its description, and comments of others start with their name.
- What is in the trash, the activity, and statistics of tasks that were deleted.
- Links for guests, walls and calendars, webhooks and API keys.

## Keep in sync with another app

Instead of importing once, Wobbo can stay in sync with your account at another app, or [on another
Wobbo](#between-two-wobbo-servers). Set it up under *Settings → Your data*. You need the API key of your account there,
and choose which projects to sync and in which direction:

- **Both ways**: what changes on one side also changes on the other. If you rename a task here and change its date
  there, both get both. If the same thing changes on both sides at once, the other app wins.
- **From the other app to Wobbo**: nothing changes there. What you change here stays, until the same thing changes there.
- **From Wobbo to the other app**: nothing changes here.

What goes along: adding, changing, moving, completing, reopening and deleting tasks, subtasks, new sections and new
comments.

- **How fast**: within about ten seconds while you have Wobbo open, and as soon as you open it. Otherwise once a
  minute, and less often when nothing changes for a while, up to half an hour. What you change here goes there after
  a few seconds.
- **Same tasks**: projects and tasks that you imported before are recognized, so nothing is added twice. What differed
  before you started stays like that until it changes again.
- **Projects that are only here** go there when you choose them. You can also have projects that you add
  later go there by themselves.
- **When it stops working**, such as when the key was replaced, you always get a notification: here, on your devices
  and by email if the server can send that. There is no setting to turn these off. The notification goes away once it
  works again, or when you stop syncing.
- **Who does it**: tasks are for the same person on both sides. Wobbo links people who share a project here and there
  when they have the same email address, or sync that account themselves. You can change that under *People*.
- **Administrators** can turn it off for everyone under *Administration → Settings*. Who uses it gets a notification,
  and it goes on when it's turned on again.
- **The key** is stored encrypted and never shown again. *Stop syncing* erases it, and keeps all tasks on both sides.

It's careful with what can't be undone:

- **Deleted there**: goes to the trash here, unless you turn that off. A task stays if it has subtasks that are only
  here, or if you moved it to another project.
- **Deleted here**: stays there, unless you choose otherwise, as the other app has no trash. Even then it waits ten
  minutes, so you can undo it, and only counts for tasks that you or someone else in the project deleted. Deleting,
  archiving or leaving a project, or emptying the trash, deletes nothing there.
- **Much at once**: Wobbo changes nothing and asks you first if more than a small part of your tasks would be deleted
  (at most 10 to 50 in a day), completed, or lose their name, description or labels (30 to 100). For a few tasks that
  is more than half. It also asks before adding more than 300 tasks there. This goes for both directions, and what
  happened earlier that day counts too.

What doesn't go along, in either direction: completed tasks from before (an import can get those), files, filters,
durations, location reminders, the order of tasks, and deleted comments. Changes to your own comments, and new names
of sections and of your own projects, only come here. A deadline there goes in the description. So does a repeat that
Wobbo doesn't know, and then the date still follows. Repeats that the other app doesn't know, such as `every ~2 weeks`,
only send their date.

#### Projects that you share there

When you share a project at the other app, each of you can sync it, and you get one project together here:

- Who starts to sync it joins the project of the person who already does, by itself. Its owner gets a notification.
  This only happens when both of you are in it there, and every open task in it comes from there. Anything else in that
  project can be seen too, such as tasks that you completed here.
- If there are also tasks that are only here, Wobbo doesn't share it without asking. The owner gets a notification to
  share it, and until then you get a project of your own.
- Who left a project here or was removed from it doesn't get back in like this. Neither does this happen with another
  Wobbo server, where you share a project yourself.

If you have the same project twice, such as when you both imported it before, Wobbo offers to **merge** yours into the
other one. You see that right after you set up syncing, at the top of the project, and in the sync settings. It first
tells what will happen: tasks and comments that are only in yours move there, and for tasks in both the other one stays
as it is. Your old project goes to the archive with what is left, so nothing is deleted. Links for guests and API keys
don't move along.

### Between two Wobbo servers

Use this for projects that are on another server, such as one at work or of a friend. Choose *Sync another Wobbo* and
enter its address. Wobbo checks that it can sync with that server, and then links to the page there to create an API
key. That key can be limited to some projects, and with one that only reads nothing can change there. Only set this up
on one of both servers.

All of the above goes for this too, with some differences:

- Every repeat goes along, also `every ~2 weeks`.
- What is deleted goes to the trash on the other server, so it can be restored there. A restored task comes back on
  both sides.
- Taking turns, waiting for another task or a date, and the look of a project stay on their own server.
- A project can go from one server to the next and on to a third, but not back to where it already is. Wobbo leaves out
  such a project, and says so under *Recent changes*.
- A server on your own network can only be used by administrators, unless
  [`WOBBO_WEBHOOKS`](configuration.md) says otherwise.

The two servers talk in a [documented format](sync-format.md).

## Turn features off

Under *Settings, General, Features* everyone can turn off what they don't use: *Plan my day*,
*Templates*, *Chores*, *Waiting tasks* and *Statistics*. Their buttons, menu items and shortcuts disappear, and
typing `wait until monday` or `every ~2 weeks` no longer does something special.

It only changes what you see, and nothing is lost. Tasks that already wait, take turns or repeat
roughly keep doing so, and you can still change that. The same goes for those that others set up
in a project you share.

## Your own look

*Dark sidebar* in the settings makes the sidebar dark next to a light page.

Below the theme and color in the settings, **Advanced** opens a dialog with more to choose, next to a preview: colors for the background, sidebar, tasks, text and accent, the font, text size, spacing, corners and how tasks in lists are set apart. The fonts come with the app, under the [Open Font License](../web/public/fonts-license.txt). Start from a ready-made look, or paste one that someone shared as text.
**Priorities and dates** have colors of their own there, with a few ready-made sets. One of those is easy to tell apart
when you don't see all colors.
Dark mode follows the colors for light mode until you choose its own, and the other way around. Everything else, such as lines and dialogs, follows from your colors. Text that would be hard to read is shown in a clearer shade.

## Two-step sign-in

Under *Settings, Account* you can also ask for a code when signing in with your password. It comes from an
authenticator app (TOTP) on your phone, or a password manager that has one. Scan the QR code, save the backup codes,
and enter a code to turn it on. Nothing changes before that.

Each of the ten backup codes gets you in once without your phone. You can create new ones at any time, which stops
the old ones. Without both, an administrator can [turn it off for you](administration.md#locked-out).

A link to choose a new password asks for a code too. [Single sign-on](single-sign-on.md) doesn't, as the provider has its
own second step. API keys, calendar links and guest links work without a code.

## On a phone

Choose *Install* or *Add to Home Screen* in the menu of your browser to use Wobbo like any other
app. This needs HTTPS.

- **Swipe** a task to the right to complete it, or to the left to pick a date.
- **Hold** a task to drag it. Hold a project, label or page under *Browse*, or *Today* or *Upcoming* at the bottom, for its menu.
- **Pull down** a dialog or an open task to close it. The back button closes what is on top too.
- **Share** a page or text from another app to Wobbo to add it as a task, and hold the icon of the app
  to add a task or search right away. Android has both, iPhones and iPads don't.

The apps for [Android](android.md) and [iPhone](ios.md) also have widgets for your home screen.

There is no pulling to refresh, as changes show up by themselves. After an upgrade of the server, Wobbo refreshes itself
once you were away for half an hour. While you are using it, it only says that there is a new version.

## Keyboard and mouse

Press `?` in the app for this list.

| Key | What it does |
| --- | --- |
| `q` | Add a task |
| `/` or `Ctrl K` | Search |
| `g` then `i`, `t`, `u`, `p`, `n` or `s` | Go to inbox, today, upcoming, plan my day, notifications or settings |
| `m` | Show or hide the sidebar |
| `↑` `↓` or `j` `k` | Go to a task, or on to the next one after completing it |
| `Enter`, `e` or `x`, `d`, `1` to `4`, `Delete` | Open it, complete it, change its date, its priority, or delete it |
| `j` `k`, `e`, `d`, `1` to `4` in an open task | Go to the next or previous one, or the same as in a list |
| `Alt ↑` `Alt ↓` | Move it up or down |
| `s`, or `Ctrl` click | Select several tasks |
| `Shift` click, `Shift ↑` `Shift ↓` | Select a range |
| `Ctrl A` | Select all tasks on the page, once one is selected |
| `Menu` or `Shift F10` | More actions for a task |
| `z` or `Ctrl Z` | Undo what you just did, as long as *Undo* is on screen |
| `Ctrl Space` | While typing, turn a word that lights up into plain text |
| `1` to `4`, `e`, `o`, `Backspace` in *Plan my day* | Choose a day, complete it, open it, or go back |
| `Esc` | Close, or clear the selection |

A right click opens the menu of a task. On a touch screen, choose *Select* in the
⋯ menu of a task, and then tap others to select several. The ⋯ at the end of the bar has more to do with those, such as
assigning them.

Completed tasks can be selected the same way, to delete many of them at once. The
*Select* button above the list does this without holding a key.

Keys of a single letter, digit or sign can be turned off in the settings, under **Keyboard**. That helps when you use your voice
to type. It counts for the device you are on, and all other keys keep working.

Everything can be done without a mouse. In an open task, the arrow keys also go between its name and description. In menus, use the arrow keys, `Home` and `End`. `Tab` right after
opening a page offers to skip the sidebar. Screen readers are told which page opened, where a
task moved to, and what can be undone. The colors that come with the app keep text easy to read, and the high contrast
mode and reduced motion of your device are followed.
