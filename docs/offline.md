# Working offline

Open the app once while online. From then on it opens without a connection, with
all open tasks, projects and comments. Changes are kept on the device, also when
you close the app, and are sent in order once the server can be reached.

- If others changed the same thing, the change that reaches the server last wins.
  This goes by field, so new dates don't undo a new name.
- New tasks for a project that is gone by then end up in your inbox.
- Changes that can't be saved are never dropped silently. You are told which one
  it was, and can copy what you wrote.
- Inviting people, changes to your account and signing in or out need a connection.
- Signing out removes everything from the device.

Browsers only allow this with HTTPS, or on `localhost`. Without it, a page that is
open keeps working when the connection is gone, but it can't be opened again.

Safari can remove what a website stored after a week without a visit. Add the app
to the home screen of an iPhone or iPad to prevent that.
