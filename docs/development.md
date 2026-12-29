# Development

You need Rust and Node.js. This runs the server with SQLite, and the web
interface with hot reloading on <http://localhost:5173>:

```sh
(cd web && npm install && npm run build)
cargo run
cd web && npm run dev
```

`cargo build --release` puts everything in one binary, including the web
interface from `web/dist`, so run `npm run build` first.

```sh
cargo test
TEST_DATABASE_URL=postgres://user:password@localhost/db cargo test
(cd web && npm run check && npm test)
```

The browser tests start a server of their own for each test, using what was built
last:

```sh
(cd web && npm run build) && cargo build
cd web && npx playwright install chromium firefox webkit
npm run test:browser -- --project=chromium
```

`wobbo demo` fills an empty database with examples, which is useful to try things with:

```sh
export WOBBO_DATABASE_URL='sqlite://demo.db?mode=rwc'
cargo run -- demo "plenty of examples"   # the password for all accounts
cargo run
```

## Screenshots

This takes all pictures in `docs/images`, and writes [the page](screenshots.md) that shows them.
It starts a server with the examples, so it doesn't touch your data.

```sh
(cd web && npm run build) && cargo build
cd web && npm run screenshots
```

Which pictures there are, and what is written with them, is in `web/screenshots/docs.spec.ts`.

See [How it works](how-it-works.md) for where to find things.
