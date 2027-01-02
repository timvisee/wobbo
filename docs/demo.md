# Demo mode

Let anyone try Wobbo on your server, without signing up. Visitors open an account of
their own with one click. It has a few projects with examples in it, and is deleted
after a day. See it at [demo.wobbo.app](https://demo.wobbo.app/).

This is different from the command `wobbo demo`, which fills a database with examples
for [yourself](development.md).

## Turn it on

Use a server that is only for this, without any real data.

1. Start it with `WOBBO_DEMO=true`, and create the first account right away. That is the
   administrator. Nobody can open a demo before that.
2. Turn on two-step sign-in for it under *Settings, Account*.
3. To link back to your website from the sign-in page, set a back link under
   *Administration, Settings*.

| Setting | Default | What it does |
| --- | --- | --- |
| `WOBBO_DEMO` | `false` | Let visitors open demo accounts. |
| `WOBBO_DEMO_HOURS` | `24` | Hours until an account is deleted. |
| `WOBBO_DEMO_EMAIL_DOMAIN` | `example.com` | For the made up addresses of the accounts, such as `sunny.otter.k7pm2@example.com`. Nothing is sent there. |
| `WOBBO_DEMO_PER_ADDRESS` | `50` | Accounts that one IP address can open in a day, or one /64 network with IPv6. `0` for no limit. |
| `WOBBO_DEMO_MAX_ACCOUNTS` | `2000` | Accounts at the same time. Visitors read that the demo is full after that. `0` for no limit. |
| `WOBBO_DEMO_EMAIL` | `false` | Let these accounts send email: invites and notifications. Leave this off when anyone can visit. |
| `WOBBO_HIDE_SIGN_IN` | `false` | Show only the demo on the sign-in page. Needs `WOBBO_DEMO=true`. |

With a hidden sign-in form, add `?sign-in` to the address to get it back, such as
`https://demo.example.com/?sign-in`. This only hides it, so it protects nothing.

## How it works for visitors

- They choose a name, or take the one that is filled in. There is no password.
- To use the same account on a phone, they open *Settings, Account* where they are signed
  in. It shows the address of the account, a code and a QR code. *Use it on another device*
  under the time that is left goes there too. On the phone they choose
  *Use my demo on this device*. A code works once, for 10 minutes. This works for the
  Android and iPhone apps as well.
- The top of the sidebar tells how much time is left, with a circle that fills up. They can
  delete the account earlier there.
- Sam and Alex are in some of the projects, to show how sharing works. All demo accounts
  have the same two, and nobody can sign in as them. They stay as long as the last demo
  account, and limits don't count for them.

## Keep an account

Under *Administration, People*, demo accounts have a label and a filter. Choose *Make
regular account…* in the menu of one to keep it, with a real email address. You get a link
for them to choose a password. Nothing is limited or deleted after that.

## What they can't do

Anyone can open one, so these accounts can do less:

- Change their email address, set a password, or use two-step or single sign-on. The
  account would otherwise stay reachable in another way.
- Send email or [ntfy](features.md#reminders-and-calendar) notifications. Notifications of
  the browser work, but only through the services of Google, Mozilla, Apple and Microsoft.
- Share projects with regular accounts. They can share with other demo accounts whose
  address they know, with 10 people per hour. Other addresses look like they don't exist.
- Use a picture of their own as a header.
- Have more than 20 projects, 1,000 tasks, 2 API keys and 2 webhooks, also when the
  server allows more.
- Make more than 1,000 changes per hour, or send more than 20 MB per day.
- Send webhooks to the network of the server, even with `WOBBO_WEBHOOKS=everyone`.
- Become administrator.

Guest links and wall displays do work, and tell visitors that the page comes from a demo.
The end of an account is fixed when it's opened, and checked with every request. Nothing
that they do moves it. Turning demo mode off later still deletes the accounts in time.

## Recommended for a public server

```sh
WOBBO_PUBLIC_URL=https://demo.example.com
WOBBO_DEMO=true
WOBBO_HIDE_SIGN_IN=true
# The defaults of these are fine for most.
WOBBO_DEMO_HOURS=24
WOBBO_DEMO_PER_ADDRESS=50
WOBBO_DEMO_MAX_ACCOUNTS=2000
# Nobody needs to send requests to your own network.
WOBBO_WEBHOOKS=public
```

- **Use PostgreSQL**, as many people change things at the same time.
- **Leave out email**, and keep open sign-up off. Without a mail server nothing can be
  sent in your name.
- **Make sure that Wobbo sees the address of each visitor.** Otherwise everyone counts as
  one, and the demo is closed for the day after 50 accounts. Your proxy has to send
  `X-Forwarded-For`. See [Security](security.md#what-you-have-to-do). Behind a service such
  as Cloudflare, also let your proxy trust the addresses of that service.
- **Keep it away from your other servers.** Webhooks and syncing send requests to addresses
  that visitors choose. Addresses of private networks are refused, but a separate machine
  or network is safer.
- **Use a name of its own**, such as `demo.example.com`. Visitors can make public pages
  with guest links. If someone abuses those, it's not your main address that gets a bad name.
- **Keep fewer backups**, as there is nothing in them to go back to. Backups also have the
  accounts that were deleted since. What demo accounts do stays in the audit log for 3 days.

A limit for each address doesn't stop someone who has many of them. They can fill the
demo until the accounts expire, and then `WOBBO_DEMO_MAX_ACCOUNTS` protects the server.
