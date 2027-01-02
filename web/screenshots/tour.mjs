// Everything on https://wobbo.app/tour/: the rooms, what there is to see in them, and how to
// get there for a picture. See "The tour" in docs/development.md.
//
// `npm run tour:computer`, `tour:android` and `tour:iphone` take the pictures, of everything or
// just of the names after `--`. `npm run tour:page` writes the page.

/**
 * @typedef {object} Way How to get to what's in the picture.
 * @property {string} [page] A path, where `project:Name` and `task:Name` become the one with that name.
 * @property {(string | { fill: string, text: string })[]} [tap] The text on what to tap after that, or a field to fill.
 * @property {boolean} [syncing] Once it syncs with the imitation of Todoist.
 * @property {string} [type] What to type at the end.
 * @property {string} [scroll] The heading to scroll to, on a computer.
 *
 * @typedef {object} Stop
 * @property {string} id Also the name of its pictures.
 * @property {string} title
 * @property {string} text
 * @property {boolean} [wide] Gets all of the width on a computer.
 * @property {boolean} [tablet] The picture of the computer is of a tablet, and always there.
 * @property {Way} [computer]
 * @property {Way} [android]
 * @property {Way} [iphone]
 */

/** @type {{ id: string, name: string, title: string, text: string, everywhere?: boolean, more?: string[], stops: Stop[] }[]} */
export const ROOMS = [
  { id: 'window', name: 'By the window', title: 'See what the day looks like', text: 'Only what matters today. The rest is behind the curtain.', stops: [
    { id: 'today', wide: true, title: 'Today', text: 'What’s due, what slipped, and chores whose time has come.',
      computer: { page: '/today' }, android: { page: '/today' }, iphone: { page: '/today' } },
    { id: 'plan', title: 'Plan my day', text: 'One card at a time. Swipe it to today or tomorrow, until the day is doable.',
      computer: { page: '/plan' }, android: { page: '/plan' }, iphone: { page: '/plan' } },
    { id: 'upcoming', title: 'Upcoming', text: 'The days ahead. Move things around before it gets busy.',
      computer: { page: '/upcoming' }, android: { page: '/upcoming' }, iphone: { page: '/upcoming' } },
  ] },
  { id: 'desk', name: 'At the desk', title: 'Get it out of your head', text: 'Write it the way you’d say it, then get on with your day.', stops: [
    { id: 'add', wide: true, title: 'One line is enough', text: 'I pick out the day, the project, the label and the priority while you type.',
      computer: { page: '/today', type: 'Water the plants every monday 9:00 p2 #Home @quick' },
      android: { page: '/today', tap: ['Add task'], type: 'Call mom tomorrow 19:00 p2 @quick' },
      iphone: { page: '/today', tap: ['Add task'], type: 'Call mom tomorrow 19:00 p2 @quick' } },
    { id: 'task', title: 'Everything in one place', text: 'Notes, subtasks, comments, and who did what.',
      computer: { page: 'project:Home', tap: ['Compare home insurance'] }, android: { page: 'task:Compare home insurance' }, iphone: { page: 'task:Compare home insurance' } },
    { id: 'waiting', title: 'Not now', text: 'Hide a task until Friday, or until another one is done. It comes back by itself.',
      computer: { page: '/waiting' }, android: { page: '/waiting' }, iphone: { page: '/waiting' } },
    { id: 'search', title: 'Where did I put that?', text: 'Tasks, projects, labels, settings. Start typing, and I’ll go and look.',
      computer: { page: '/today', type: 'pla' }, android: { page: '/search', type: 'pla' }, iphone: { page: '/search', tap: ['Tasks, projects, settings and more'], type: 'pla' } },
  ] },
  { id: 'workshop', name: 'In the workshop', title: 'Room for bigger plans', text: 'A trip, a move or a whole website. Every project gets its own workbench.', stops: [
    { id: 'board', wide: true, title: 'Boards', text: 'Drag tasks from column to column, or just enjoy the view.',
      computer: { page: 'project:Trip to Norway' }, android: { page: 'project:Trip to Norway' }, iphone: { page: 'project:Trip to Norway' } },
    { id: 'list', title: 'Lists', text: 'Prefer a list? It’s the same project, in sections that fold.',
      computer: { page: 'project:Home' }, android: { page: 'project:Home' }, iphone: { page: 'project:Home' } },
    { id: 'headers', title: 'A view on top', text: 'Pick one of 55 drawings for your project, from campsite to confetti. Or use your own photo.',
      computer: { page: 'project:Trip to Norway', tap: ['Project actions', 'Look…', 'More headers'] },
      android: { page: 'project:Trip to Norway', tap: ['Project actions', 'Look…', 'More headers'] }, iphone: { page: 'project:Trip to Norway', tap: ['More', 'Look', 'More headers'] } },
    { id: 'templates', title: 'Do it again', text: 'Save a good list as a template and use it again. The dates move along.',
      computer: { page: '/settings/templates' }, android: { page: '/settings/templates' }, iphone: { page: '/settings/templates' } },
  ] },
  { id: 'living', name: 'In the living room', title: 'Better together', text: 'For the people you live, work or travel with, even if they don’t want yet another account.', stops: [
    { id: 'share', wide: true, title: 'Invite people, or send a link', text: 'You choose what guests can see and do.',
      computer: { page: 'project:Groceries', tap: ['Share'] },
      android: { page: 'project:Groceries', tap: ['Project actions', 'Share and guest links…'] }, iphone: { page: 'project:Groceries', tap: ['More', 'People'] } },
    { id: 'notices', title: 'What did I miss?', text: 'Comments, and tasks that someone gave you.',
      computer: { page: '/today', tap: ['Notifications, 4 unread'] }, android: { page: '/notices' }, iphone: { page: '/notices' } },
    { id: 'activity', title: 'Who did that?', text: 'Every change, by everyone, in all of your projects.',
      computer: { page: '/activity' }, android: { page: '/activity' }, iphone: { page: '/activity' } },
  ] },
  { id: 'kitchen', name: 'In the kitchen', title: 'Whose turn is it?', text: 'Ask the wall. I keep track of the chores and the shopping, so that nobody has to.', more: ['../kitchen/', 'More about the kitchen'], stops: [
    { id: 'wall', wide: true, tablet: true, title: 'On the wall', text: 'Hang up an old tablet, and everyone sees what’s up. It turns dark in the evening.',
      computer: { page: 'wall' } },
    { id: 'chore', title: 'Everyone gets a turn', text: 'Check off a chore, and it goes to the next person. I remember who did it last.',
      computer: { page: 'project:Home', tap: ['Take out the bins'] }, android: { page: 'task:Take out the bins' }, iphone: { page: 'task:Take out the bins' } },
    { id: 'guest', title: 'The shopping list', text: 'See what’s already in the basket. With a guest link, nobody needs an account.',
      computer: { page: 'guest' }, android: { page: 'project:Groceries' }, iphone: { page: 'project:Groceries' } },
  ] },
  { id: 'wardrobe', name: 'In the wardrobe', title: 'Dress me up', text: 'I look good in everything. Try me.', stops: [
    { id: 'appearance', wide: true, title: 'Your own colors', text: 'Colors, a font and spacing, with a preview while you pick.',
      computer: { page: '/settings', tap: ['Customize…'] }, android: { page: '/settings/appearance' }, iphone: { page: '/settings/appearance' } },
    { id: 'features', title: 'Only what you use', text: 'Turn off the rest, and I’ll put it away.',
      computer: { page: '/settings', scroll: 'Features' }, android: { page: '/settings/features' }, iphone: { page: '/settings/features' } },
  ] },
  { id: 'attic', name: 'Up in the attic', title: 'I keep everything', text: 'All that you’ve done, neatly in boxes. I’m a bit proud of you.', stops: [
    { id: 'statistics', wide: true, title: 'Look how far you got', text: 'Set a daily goal, keep a streak if you like those, and see when you get things done.',
      computer: { page: '/statistics' }, android: { page: '/statistics' }, iphone: { page: '/statistics' } },
    { id: 'completed', title: 'Done is done', text: 'For when you wonder if you really did it. You did.',
      computer: { page: '/completed' }, android: { page: '/completed' }, iphone: { page: '/completed' } },
  ] },
  { id: 'cellar', everywhere: true, name: 'Down in the cellar', title: 'The boring bits, sorted', text: 'For whoever looks after the server. I do the chores, and tell you when something is wrong.', stops: [
    { id: 'admin', wide: true, title: 'How is it doing?', text: 'Health, activity and free space, on one page.',
      computer: { page: '/admin' } },
    { id: 'people', title: 'Who has a key?', text: 'Invite people, help them sign in, or close an account.',
      computer: { page: '/admin/people' } },
    { id: 'backups', title: 'A spare of everything', text: 'I make a backup every day. Go back to one, and undo that if it was a mistake.',
      computer: { page: '/admin/maintenance', scroll: 'Backups' } },
    { id: 'rules', title: 'Your house, your rules', text: 'Who can sign up, what guests can do, and where the limits are.',
      computer: { page: '/admin/settings' } },
  ] },
  { id: 'door', everywhere: true, name: 'At the front door', title: 'Bring your things', text: 'Your lists can move in today. Or leave them where they are, and I’ll keep both in sync.', stops: [
    { id: 'sync', wide: true, title: 'In sync with Todoist', text: 'Pick the projects and the direction. I carry the changes over, one way or both.',
      computer: { page: '/settings/data', tap: ['Sync Todoist…', { fill: 'Paste it here:', text: 'secret-token' }, 'Continue'] } },
    { id: 'import', title: 'Or move in for good', text: 'From Todoist, Google Tasks, another Wobbo, or a file.',
      computer: { page: '/settings/data', scroll: 'Import' } },
    { id: 'synced', title: 'Both up to date', text: 'See what came in, and who’s who on the other side.',
      computer: { page: '/settings/data', scroll: 'Keep in sync', syncing: true } },
    { id: 'keys', title: 'Let others knock', text: 'API keys and webhooks, to connect your own scripts.',
      computer: { page: '/settings/api' } },
  ] },
]

export const PASSWORD = 'plenty of examples'
