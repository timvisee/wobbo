# Set up a server

Wobbo is a single program with the web interface inside. It keeps everything in
PostgreSQL or SQLite.

| | Good for |
| --- | --- |
| **PostgreSQL** | Any size. Use it from about a thousand accounts. |
| **SQLite** | A household or small team. Nothing else to run, and backups are automatic. |

There is no tool yet to move from one to the other, so choose with care.

## With containers and PostgreSQL

```sh
cp .env.example .env   # set POSTGRES_PASSWORD and WOBBO_PUBLIC_URL
docker compose up -d
```

## With one container and SQLite

```sh
docker build -t wobbo .
docker run -d --name wobbo --restart unless-stopped \
  -p 127.0.0.1:8080:8080 -v wobbo:/data \
  -e WOBBO_PUBLIC_URL=https://todo.example.com wobbo
```

## Without containers

You need Rust and Node.js to build it, not to run it:

```sh
(cd web && npm ci && npm run build)
cargo build --release
sudo install target/release/wobbo /usr/local/bin/
```

With systemd, as `/etc/systemd/system/wobbo.service`:

```ini
[Unit]
Description=Wobbo
After=network-online.target
Wants=network-online.target

[Service]
ExecStart=/usr/local/bin/wobbo
# Where the database goes, and the settings in a file called .env
WorkingDirectory=/var/lib/wobbo
StateDirectory=wobbo
DynamicUser=yes
Restart=on-failure

[Install]
WantedBy=multi-user.target
```

## The first account

Open <http://localhost:8080> and **create your account right away, as the first one
becomes administrator**. Others need an invite, which you find in the menu under your
name. You can also allow everyone to sign up.

To look around first, fill an empty database with examples:

```sh
wobbo demo                                                # with SQLite, in this directory
docker run --rm -v wobbo-demo:/data wobbo wobbo demo  # with a container
```

It prints three accounts to sign in with. Start the server with the same database
to see them, and use another database for the real thing. The command
does nothing when there are accounts already.

## HTTPS

Put a reverse proxy in front before others use it. Without HTTPS, everyone on the
way can read along, and browsers don't allow [working offline](offline.md) and
notifications. Set `WOBBO_PUBLIC_URL` to the address that people use.

With [Caddy](https://caddyserver.com), which also takes care of the certificate:

```
todo.example.com {
    reverse_proxy 127.0.0.1:8080
}
```

With nginx:

```nginx
server {
    listen 443 ssl;
    server_name todo.example.com;
    ssl_certificate     /etc/ssl/todo.pem;
    ssl_certificate_key /etc/ssl/todo.key;
    client_max_body_size 32m;

    location / {
        proxy_pass http://127.0.0.1:8080;
        proxy_set_header Host $host;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
    }
    # Live updates, which shouldn't be held back.
    location /api/events {
        proxy_pass http://127.0.0.1:8080;
        proxy_set_header Host $host;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_buffering off;
        proxy_read_timeout 1h;
    }
}
```

`X-Forwarded-For` limits guessing passwords by address. It's used when the proxy is
on the same machine or a private network.

## Upgrade

1. [Make a backup](backups.md).
2. Get the new version, and build it again. With compose that is
   `git pull && docker compose up -d --build`.
3. The database is changed when the server starts. An older version can't use
   it after that, so going back means putting back the backup.

Apps that are open update by themselves. To keep people out while you work on it, use
[maintenance mode](administration.md#maintenance-mode).

## Good to know

- Run a single instance. Live updates don't reach users on another one.
- `/healthz` tells whether the server works, also during maintenance.
- Dates and times have no timezone: 9:00 is 9:00 wherever you are.
