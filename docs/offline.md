# Working offline

Open the app once while online. From then on it opens without a connection, with
all open tasks, projects and comments. Changes are kept on the device, also when
you close the app, and are sent in order once the server can be reached.

- If others changed the same thing, the change that reaches the server last wins.
  This goes by field, so new dates don't undo a new name.
- New tasks for a project that is gone by then end up in your inbox. If only the
  section or parent task is gone, they stay in the project.
- Changes that can't be saved are never dropped silently. You are told which one
  it was, and can copy what you wrote.
- If something between you and the server, such as a proxy with a size limit, keeps
  refusing one change, you can skip it to send the rest.
- A login page in between, of a proxy or the Wi-Fi on a train, keeps the app from
  reaching the server. It says so, and has a button to open that page.
- When your session ended, changes stay on the device until you sign in again. Someone
  else who signs in there meanwhile doesn't see or send them.
- When the browser can't store changes, for example because the disk is full, the
  app says so and asks before it closes. The Android app says so too. Keep it open until
  your changes are sent.
- A short interruption isn't mentioned. With a poor connection, the app shows how many
  changes it is still sending.
- Inviting people, changes to your account and signing in or out need a connection.
- Signing out removes everything from the device.

[Guest links](features.md#guest-links) do the same for the list that they show.

Browsers only allow this with HTTPS, or on `localhost`. Without it, a page that is
open keeps working when the connection is gone, but it can't be opened again.

After an upgrade of the server, an app that is still open moves to the new version by
itself when you come back after half an hour, unless you were typing something. While
you are using it, it only says that there is a new version.

Safari can remove what a website stored after a week without a visit. Add the app
to the home screen of an iPhone or iPad to prevent that.
