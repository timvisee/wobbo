# Security

What protects a server that is open to the internet, what it leaves to you, and
what to do when something is wrong.

## What you have to do

1. **Create the first account right away.** It becomes administrator, whoever makes it.
2. **Use HTTPS**, with a [reverse proxy](server.md#https) in front, and set
   `WOBBO_PUBLIC_URL` to an address that starts with `https://`. Cookies are then
   never sent without it.
3. **Don't let anyone go around the proxy.** Let Wobbo listen on `127.0.0.1`, or on
   a network that only the proxy is on. It believes `X-Forwarded-For` from private
   addresses, so others there could pretend to come from anywhere. If you can't prevent that,
   set [`WOBBO_TRUSTED_PROXIES`](configuration.md) to the address of the proxy.
4. **Let the proxy set `X-Forwarded-For`.** Caddy does this by itself, for nginx it's in
   the [example](server.md#https). Without it everyone counts as one address: a few wrong
   passwords by one person then keep others out for some minutes.
5. **Keep sign-up closed**, which is the default. Send invites instead. For a server that
   anyone can try, see [Demo mode](demo.md).
6. **Protect the backups and `.env`.** Backups have everything of everyone, and are not
   encrypted.
7. **Update** when there is a new version, and the proxy and system as well.

It's good to have your proxy send `Strict-Transport-Security`, once you're sure to keep
HTTPS on that name. Wobbo doesn't do this for you, as it's hard to take back.

## What protects what

**Accounts.** Passwords are hashed with Argon2, and easy ones are refused. After 10 wrong
ones for an account from one address, or 50 from one address in total, you have to wait
for 15 minutes. After 100 wrong ones for an account it's closed to everyone for that
long, so someone who really wants to can keep you from signing in. Anyone who is
already signed in doesn't notice. Administrators can change both the number and the
time under *Administration, Settings*, the others go along with it. They also get a
warning after 100 failed attempts in an hour. Restarting the server starts counting again.

With two-step sign-in a password isn't enough. After 5 wrong codes you have to wait
as well. People turn it on under *Settings, Account*.

**Sessions.** Cookies can't be read by scripts. You can see where you're signed in and end
that under *Settings, Account*. A new password signs out all other devices. It only ends
access for API keys, webhooks, the ntfy topic, displays, invites, guest links, the calendar and syncing with other
apps when you ask for that, so do so if someone else got in.

**Projects.** Every request checks whether you're a member of the project. What you have
no access to looks the same as what doesn't exist. Everyone in a project can change
and delete its tasks. Only the owner can share, archive or delete it. Members see each
other's name and email address, and when sharing with an address you learn whether it
has an account here.

When the owner removes someone, links to join that were used stop working too, so that they
can't come back with it.

**Administrators** see how much there is, not what is in it. They can still reach
everything if they want: by making a link for a new password, or from a backup. Only
make people administrator who you trust with that.

**Other websites** can't make changes in your name, nor show Wobbo inside their pages.
Pages only run scripts that come with Wobbo, and pictures have to be JPEGs.

**Webhooks** let the server make requests. They don't follow redirects, tell nothing about
the answer but its status, and can't reach the metadata of cloud providers. Only
administrators can use addresses on your own network. The address is checked at the
moment of connecting, so changing DNS in between doesn't help. You can change who
can do this, or turn webhooks off, with
[`WOBBO_WEBHOOKS`](configuration.md).

**Too much at once.** One address can make 3000 requests per minute, which administrators can
change to 100 or more, or 0 for no limit. There are also limits on the size of requests, on what guests do, on how
often someone can start single sign-on, and on creating accounts when that is open to
everyone, which is 20 per hour from one address. With IPv6 a whole network (`/64`) counts
as one address. An API key can make 1000 requests per minute. Someone who has an account and
bad intentions can still make the server slow. Set limits on the number of
projects, tasks and such under *Administration, Settings*, or limit requests in your
proxy.

## Links that are a key

Anyone who has one of these links can use it, without an account:

| Link | Gives | To end it |
| --- | --- | --- |
| Guest link | What you chose, in one project. Can have a password and an end date. | Turn it off, or delete it |
| Wall display | Tasks with a date in the projects you chose, with names | Delete the display |
| Calendar | All your tasks with a date | Remove the link, or create a new one |
| Invite | A place in a project, or an account if an administrator made it | Revoke it |
| Link to confirm an address | A new account with that address, or that address for an account. Works once, for a day. | Change your password, for a link to another address |
| Password reset | The account. Works once, for a day when an administrator made it, or for an hour by email. | Choose a new password, or change your email address |

They are long and random, so nobody guesses them. They do end up in the history of a
browser, and possibly in the logs of your proxy. Disabling an account also stops its links,
API keys and webhooks.

People can delete their own account under *Settings, Account*. That needs their password, or their
email address when they only use single sign-on. Projects that they share go to the member with
the oldest account, everything else that is theirs is deleted. It stays in backups until those are
gone too. The only administrator can't do this.

## In the database

Of passwords, sessions, API keys, reset links and calendar links there is only a hash,
which can't be used to get in. Guest links, displays, open invites and the
secrets that sign webhooks are readable, as the app has to show or use them again. Someone
who can read the database or a backup can use those, and read all tasks.

Keys of other apps, for who [keeps in sync](features.md#keep-in-sync-with-another-app), are encrypted with
`WOBBO_SECRET_KEY` or the `.key` file next to an SQLite database. Neither is in the database or its backups.

After a leak: use *Sign out everyone else* under *Administration, People*, make new guest links and displays, revoke open
invites, and renew the secrets of webhooks. If your `.env` leaked too, change the passwords in that as well.

## Keep an eye on it

The [audit log](administration.md) says who signed in or failed to, who got
access to what, and what administrators did. Failed attempts are in the log of the
server too, for tools such as fail2ban. At the normal log level it has no secret links in it.
Don't leave `RUST_LOG` at `debug` or `trace`, which logs the address of each request.

## Report a problem

Did you find a way around any of this? Please tell the maintainer privately, not in a
public issue, and give them time to fix it before you tell others. Say which
version you use, what you did, and what you could reach.
