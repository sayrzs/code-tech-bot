# Guild Desk

A multipurpose Discord bot and web dashboard written in Rust on [Cordforge](https://github.com/sayrzs/discord-library): tickets, moderation, protection, community tools and levels, in English and Arabic.

Two programs: `guild-desk` (Rust) runs the bot and the API, and `web` (Next.js, React, TypeScript) serves the site and dashboard in front of it. PostgreSQL holds all state; Redis is optional and shares rate limits and cooldowns between processes.

![Landing page](docs/screenshots/landing.png)

![Ticket](docs/screenshots/ticket-detail.png)

Screenshots show the demo server with sample data. More are in [docs/screenshots](docs/screenshots).

## Requirements

- Rust stable (edition 2024), Node.js 22
- PostgreSQL 16 or newer, Redis 7 (optional)
- Read access to the private `sayrzs/discord-library` repository. Cargo uses your Git credentials (`.cargo/config.toml`). CI needs a `CORDFORGE_TOKEN` repository secret.

## Discord application setup

In the Discord Developer Portal:

1. Bot: enable the Server Members and Message Content privileged intents. Without them joins, leaves, automatic roles and anti-raid are off, and transcripts and duplicate detection are limited. The bot logs a warning at startup.
2. OAuth2: add the redirect `<DASHBOARD_URL>/auth/discord/callback`.
3. Install with the `bot` and `applications.commands` scopes. Permissions: View Channels, Send Messages, Attach Files, Read Message History, Manage Channels, Manage Roles, Manage Messages, Moderate Members, Kick Members, Ban Members, View Audit Log, Manage Server. The dashboard's "Add the bot" link requests exactly these.
4. Place the bot's role above every role it must assign or restrain.

## Configuration

Copy `.env.example` to `.env` (ignored by Git) and fill it in. The binary reads the process environment, so load the file first:

```bash
set -a; . ./.env; set +a
```

| Variable | Meaning |
| --- | --- |
| `DISCORD_TOKEN` | Bot token |
| `APPLICATION_ID` | Application ID. Registration refuses to run if it does not match the token |
| `DISCORD_CLIENT_SECRET` | OAuth2 client secret |
| `DISCORD_REDIRECT_URI` | Exactly the redirect registered above |
| `GUILD_ID` | Test server for `register-guild` and `check` |
| `DASHBOARD_URL` | Public origin, for example `https://desk.example.com`. Writes from other origins are refused. Cookies are `Secure` when it starts with `https://` |
| `DATABASE_URL` | PostgreSQL connection string |
| `REDIS_URL` | Optional |
| `SESSION_SECRET` | At least 32 random characters (`openssl rand -hex 32`). Changing it signs everyone out |
| `HOST`, `PORT` | Listen address of `guild-desk`, default `127.0.0.1:8080`. Keep it private; the site forwards to it |
| `API_URL` | Where the site finds `guild-desk`, default `http://127.0.0.1:8080` |
| `RUST_LOG` | Log filter, default `info` |
| `SHARD_COUNT`, `SHARD_IDS` | Leave empty for automatic sharding. To split across processes, give the total and this process's IDs (`0,1`) |

## Build

Build once; do not compile on the server at each start.

```bash
(cd web && npm ci && npm run build)
```

```bash
cargo build --release --locked -p guild-dashboard
```

`target/release/guild-desk` includes the migrations. The site is `web/.next/standalone`, which needs only Node.js to run.

## Run

```bash
./target/release/guild-desk migrate
```

```bash
./target/release/guild-desk register-guild
```

```bash
./target/release/guild-desk serve
```

Then the site, on port 3000:

```bash
PORT=3000 HOSTNAME=127.0.0.1 node web/.next/standalone/server.js
```

| Command | Does |
| --- | --- |
| `serve` | Bot and API in one process |
| `bot`, `web` | Each on its own |
| `migrate` | Applies database migrations (`bot`, `web` and `serve` also apply them at start) |
| `register-guild` | Registers the 37 commands to `GUILD_ID`, reads them back and fails on any difference. Other commands are left alone |
| `check` | Read-only comparison of the registered commands |
| `register-global` | Same as `register-guild`, for all servers |

Starting the bot never changes registered commands.

Put a TLS reverse proxy in front of port 3000 and set `DASHBOARD_URL` to its public address. `/healthz` and `/readyz` on port 8080 are for health checks. Stop with `SIGTERM`; work in flight gets 15 seconds.

## Upgrade and rollback

Back up before upgrading, keep the previous binary, then replace it and restart.

```bash
pg_dump --format=custom "$DATABASE_URL" > backup.dump
```

Migrations only go forward. To roll back a release that added one, stop the service, restore the backup into an empty database and start the previous binary.

## Development

Tests need a PostgreSQL user that may create databases. The Redis test is skipped when `REDIS_URL` is unset.

```bash
DATABASE_URL=postgres://user:pass@localhost/db REDIS_URL=redis://127.0.0.1:6379 cargo test --workspace --all-features
```

```bash
cargo clippy --workspace --all-targets --all-features -- -D warnings
```

The demo server answers the API on `127.0.0.1:8080` with sample data and a stand-in Discord; start the site as above and open `http://127.0.0.1:3000`. It lets anyone sign in, so never deploy it. Give it an empty database.

```bash
DATABASE_URL=postgres://user:pass@localhost/demo cargo run -p guild-dashboard --features test-support --example demo
```

| Path | Contents |
| --- | --- |
| `crates/shared` | Services, permissions, settings, migrations, rank cards |
| `crates/bot` | Commands, interactions, Gateway events, registration |
| `crates/dashboard` | Sign-in, API, checked writes and the launcher |
| `web` | Landing page, status page and dashboard |

## Website

`/` is the landing page and `/status` shows whether the dashboard, database and bot are working, from the bot's last heartbeat. Both use the bot's Discord name (read at startup, "Guild Desk" if that fails). The site holds no data and no secrets: it forwards `/api`, `/auth`, `/lang` and `/logout` to `guild-desk`, which checks every request. People who ask for reduced motion get still pages.

Some interface components come from other libraries; each file names its source. `halo-toggle-group` (cult-ui), `status-tag` and `floating-label` (interior.dev) are used directly. The speed dial (lab.xevrion.dev), tooltip (boringui.dev), app shell and pricing cards (odysseyui.com), grouped ticket list (brunodelorence.com) and standing product window (nuxus.dev) are written here after theirs.

## Ticket desk

- Priorities (low, normal, high, urgent), from the ticket card, `/ticket priority` or the dashboard. The queue lists urgent open tickets first and filters by priority.
- Replies from the dashboard, posted into the ticket channel, with a live view of the latest 50 messages.
- Saved replies, managed by server managers, sent with `/ticket reply` or picked in the dashboard.
- Staff notes, visible to the ticket's team only and never posted to Discord.
- A timeline of opening, claiming, priority changes, replies, closing and deletion.
- A block list that stops a member opening tickets (`/ticket block`, `/ticket unblock`).

## Behaviour worth knowing

- Dashboard access: Manage Server gives every page. Moderator roles see cases, reports and appeals. Support roles see their own ticket types. Banned members can appeal at `/appeals`.
- Page reads may reuse a permission check for 20 seconds. Every change checks again.
- Protection starts in simulation mode. Turn that off once the log looks right.
- Anti-nuke, anti-spam windows and pending sign-ins are held in memory, per process.
- Sign-in attempts are limited per client address, so behind a proxy all visitors share one limit of 30 a minute.
- Settings saved in the dashboard reach the bot through PostgreSQL notifications, without a restart.
