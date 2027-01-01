# Email

Email is optional. With an SMTP server in the configuration:

- people who forgot their password can ask for a link on the sign-in page
- you can let people [confirm their email address](#confirm-email-addresses)
- invites can be mailed when you create them
- everyone can choose to get their [reminders](features.md#reminders-and-calendar) by email, and an overview of the day, and to hear when someone assigns them a task or comments

Everything works without it too. You can always copy links, and send them yourself.

## Set it up

Set these in `.env`, and restart the server. With compose they go under `environment` in
`compose.yaml`, which has them as an example. The first and last are required.

| Setting | Default | What it does |
| --- | --- | --- |
| `WOBBO_SMTP_HOST` | | Name of the mail server. |
| `WOBBO_SMTP_PORT` | by security: `465`, `587` or `25` | |
| `WOBBO_SMTP_SECURITY` | by port: `tls` for 465, `none` for 25 and 1025, otherwise `starttls` | `tls` is encrypted from the start, `starttls` after connecting, and `none` never. |
| `WOBBO_SMTP_USER`, `WOBBO_SMTP_PASSWORD` | | To sign in with. Leave out both if that isn't needed. |
| `WOBBO_SMTP_FROM` | | The sender, like `Wobbo <todo@example.com>`. |

Links in emails start with `WOBBO_PUBLIC_URL`, so set that as well. To keep the
password in a file, use `WOBBO_SMTP_PASSWORD_FILE`.

A typical provider:

```sh
WOBBO_SMTP_HOST=smtp.example.com
WOBBO_SMTP_PORT=587
WOBBO_SMTP_USER=todo@example.com
WOBBO_SMTP_PASSWORD='...'
WOBBO_SMTP_FROM='Wobbo <todo@example.com>'
```

Many providers want a separate password for apps, and only accept your own address as sender.

A relay on the same network, without signing in:

```sh
WOBBO_SMTP_HOST=mail.home.arpa
WOBBO_SMTP_PORT=25
WOBBO_SMTP_FROM='Wobbo <todo@example.com>'
```

Only use `none` on a network that you trust, as passwords and links can be read along the way.
In a container, `localhost` is the container itself. For a certificate of your own, point `SSL_CERT_FILE` to a
file with the authority that signed it. That then replaces the usual ones.

## What they look like

Emails follow the light or dark theme of the mail program, and use the accent color of who gets them. The icon comes
along with the email, so nothing is loaded from your server when someone opens it. Programs that only show text get
a plain version.

The name of every task in an email is a link that opens it, and a dot in the color of its priority. The plain version has the
priority in words.

They are laid out with tables and inline styles, as Outlook and Gmail ignore much else. Some programs don't tell an
email about the dark theme, like Gmail, and may change the colors themselves. Outlook on Windows shows square corners.
Thunderbird's dark mode gives links its own color.

## Check that it works

Under *Administration, Maintenance*, *Send a test* mails your own address. When that fails
it shows what the mail server said. Other failures are in the log of the server, without
what was in the email.

If it was sent but doesn't arrive, look in the spam folder, and check that the mail server may send for
the domain of the sender.

## Problems with the server

Administrators get an email when a backup fails or something else needs attention, see
[Administration](administration.md#when-something-fails).

## When syncing stops

Someone whose sync with another app stops, such as because the key expired, always gets an email. Otherwise they
might not notice for a long time. It says when the last sync was, and that new changes aren't synced until it's solved.

## Reminders by email

These are off until someone turns them on under *Settings, General*. Each has a link to turn them off again
without signing in, and many mail programs show a button for that as well. With one click that
needs HTTPS, and a mail server that signs what it sends (DKIM). The link in an email that you forward works for
others too, but all they can do is turn these emails off.

One person gets at most 30 in an hour, and what comes after that is combined. This also works with `WOBBO_WEBHOOKS=off`, which only turns off
notifications in browsers and through ntfy.

## Confirm email addresses

Turn this on with `WOBBO_VERIFY_EMAIL=true`, or under *Administration, Settings*. It works as soon as there is a mail
server, and does nothing without one.

- **New accounts:** people enter their name and address, and get a link to choose a password. There is no account
  until they do that, so nobody can take the address of someone else. An invite stays valid until then.
- **Another address:** it's used once they open the link that goes there. The old address gets an email about it.

The links work once, for a day. Someone who tries to create an account with an address that has one already gets to see the
same as others, and the email says so. An address gets at most four of these in an hour.

It doesn't apply to the first account, as email may not work yet then. Accounts from before stay as they are, and
[single sign-on](single-sign-on.md) uses the address that the provider gives.

## Forgotten passwords

The link works once, for an hour. The page doesn't tell whether there is an account
for an address. Someone can ask four times an hour for the same address, and 20 times from the same place.
Someone who only uses single sign-on gets an email that says so, without a link to set a password.
