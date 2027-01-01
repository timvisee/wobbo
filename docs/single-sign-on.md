# Single sign-on

People can sign in with an OpenID Connect provider, next to or instead of a password. This is an
example for Authelia.

Generate a secret with `authelia crypto hash generate pbkdf2 --random`, and add
a client to the Authelia configuration using its digest:

```yaml
identity_providers:
  oidc:
    clients:
      - client_id: wobbo
        client_name: Wobbo
        client_secret: '$pbkdf2-sha512$...'
        authorization_policy: one_factor
        require_pkce: true
        pkce_challenge_method: S256
        redirect_uris:
          - https://todo.example.com/api/auth/sso/callback
        scopes: [openid, profile, email, groups]
```

Then configure Wobbo with the secret itself:

```sh
WOBBO_PUBLIC_URL=https://todo.example.com
WOBBO_OIDC_ISSUER=https://auth.example.com
WOBBO_OIDC_CLIENT_ID=wobbo
WOBBO_OIDC_CLIENT_SECRET='...'
WOBBO_OIDC_NAME=Authelia
```

Someone new gets an account with the name and email address from the provider, and without a
password. They can choose one under *Settings, Account*, after signing in at the provider again to confirm that it's them.
A few providers, such as Google, don't tell when someone last typed their password there. Then Wobbo can't check that it was
just now.

Already have an account? Connect it under *Settings, Account*. The address at the provider
can be another one, your account here keeps its own. Who has a
password too confirms with that, and can also disconnect it there. Accounts with the same
address aren't connected by themselves, unless you set `WOBBO_OIDC_LINK_BY_EMAIL`. Other providers work the same
way. These settings decide who gets in, and how:

| Setting | What it does |
| --- | --- |
| `WOBBO_PASSWORD_LOGIN=false` | Only allow single sign-on. Let everyone connect their account first. |
| `WOBBO_OIDC_BUTTON='Sign in with Authelia'` | Changes the text on the button. |
| `WOBBO_OIDC_AUTO_REDIRECT=true` | Skips the sign-in page. Only without passwords. |
| `WOBBO_OIDC_AUTO_REGISTER=false` | New people need an invite, unless everyone can sign up. |
| `WOBBO_OIDC_LINK_BY_EMAIL=true` | Connects an existing account with the same address, when the provider says it's verified. That removes its password and ends all other access to it, such as API keys, as nobody checked who made it. |
| `WOBBO_OIDC_ALLOWED_GROUPS=family,friends` | Only lets members of these groups in. |
| `WOBBO_OIDC_ADMIN_GROUPS=admins` | Members are administrators, others who sign in this way are not. |
| `WOBBO_OIDC_LOGOUT_URL=https://auth.example.com/logout` | Also signs out at the provider. |

[Two-step sign-in](features.md#two-step-sign-in) of Wobbo is only for passwords. Turn it on at the provider for
those who sign in this way.

Groups are checked when signing in, which people have to do again after
`WOBBO_SESSION_DAYS`. To lock someone out right away, disable their account under
*Administration, People*. That also stops their API keys and calendar link, which
leaving a group doesn't. There are more options in [`.env.example`](../.env.example).
