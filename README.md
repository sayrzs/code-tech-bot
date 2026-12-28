# Guild Desk

A multipurpose Discord bot and web dashboard written in Rust on [Tidewire](https://github.com/sayrzs/discord-library): tickets, moderation, protection, community tools and levels, in English and Arabic.

Two programs: `guild-desk` (Rust) runs the bot and the API, and `web` (Next.js, React, TypeScript) serves the site and dashboard in front of it. PostgreSQL holds all state; Redis is optional and shares rate limits and cooldowns between processes.

![Landing page](docs/screenshots/landing.png)

![Ticket](docs/screenshots/ticket-detail.png)

Screenshots show the demo server with sample data. More are in [docs/screenshots](docs/screenshots).

## Requirements

- Rust stable (edition 2024), Node.js 22
- PostgreSQL 16 or newer. Redis is optional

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

Two are required:

| Variable | Meaning |
| --- | --- |
| `DISCORD_TOKEN` | Bot token. The application and bot ID are read from it |
| `OWNER_ID` | Your Discord user ID. The bot messages you when it starts, with anything that is not set up. It gives no extra access |

Set these for a real deployment:

| Variable | Without it |
| --- | --- |
| `DISCORD_CLIENT_SECRET` | The bot and the public pages run, but nobody can sign in to the dashboard |
| `DASHBOARD_URL` | `http://localhost:3000`. Use your public address, for example `https://desk.example.com`. Writes from other origins are refused, and cookies are `Secure` when it starts with `https://` |
| `DATABASE_URL` | `postgres://postgres@localhost/guild_desk`, created on first start |

Everything else can be left out:

| Variable | Default |
| --- | --- |
| `REDIS_URL` | None. Only useful to share rate limits and cooldowns between several processes |
| `SHARD_COUNT`, `SHARD_IDS` | Automatic. To split across processes, give the total and this process's IDs (`0,1`) |
| `GUILD_ID` | None. The test server for `register-guild` and `check` |
| `DISCORD_REDIRECT_URI` | `DASHBOARD_URL` followed by `/auth/discord/callback` |
| `SESSION_SECRET` | Derived from the bot token, so resetting the token signs everyone out. Set at least 32 random characters to separate them |
| `HOST`, `PORT` | `127.0.0.1:8080`, the address of `guild-desk`. Keep it private; the site forwards to it |
| `API_URL` | `http://127.0.0.1:8080`, where the site finds `guild-desk` |
| `RUST_LOG` | `info` |

A local PostgreSQL that matches the default:

```bash
docker run -d --name guild-desk-db -p 127.0.0.1:5432:5432 -e POSTGRES_HOST_AUTH_METHOD=trust -v guild-desk:/var/lib/postgresql/data postgres:17
```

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
./target/release/guild-desk register-global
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
| `register-guild` | Registers the 38 commands and the "Open a ticket" message action to `GUILD_ID`, reads them back and fails on any difference. Other commands are left alone |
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

## Questions and applications

Ticket types ask up to 5 questions and application forms up to 15, five to a page. A question is a long or short answer, one choice, several choices, or a file upload. In `/ticket-setup` they are typed one per line: `Platform | one: PC, Mobile`, `Proof | optional file`.

Members apply from the button a form posts, or with `/apply`. Answers go to the review channel, where reviewer roles accept or deny. Accepting can give a role, which must be below the highest role of the manager who set it.

## One-server hosting

`host/` is a small starter for panels that run a single Rust server. It runs the database, the bot and the site together from a prepared package. Every green push to `main` publishes the bot and the site as a release. To move a server to one, write its name and checksum in the server's `VERSION` file, such as `build-1a2b3c4 <contents of app.sha256>`, and restart. A download that does not match the checksum is never run, and the version already there starts instead. Before each update the starter copies the stopped database to `data/database-before-update`.

The starter turns `synchronous_commit` off, so saves do not wait for a slow disk. A crash can lose about the last second of changes.

## Tickets

Each ticket type has its own tabs in the dashboard under Ticket panels:

- Team: support roles, support hours and working days, and what a claim does. The rest of the team can keep replying, only read, or lose sight of the ticket. Server managers always keep access.
- Closing: idle closing counts only the member's silence, never the team's. Closed channels can be deleted after a number of hours, and tickets can close when the member leaves.
- Ratings: the member gets a closing message with rating and transcript buttons. Low ratings can be sent to a separate channel.

Staff can move a ticket to another type, merge a duplicate by the same member, open one for a member, tag it, and ask the member to confirm it is solved. When an assignee loses the support role, their tickets return to the queue.

Tickets can open as private threads in a channel you choose. The bot then needs Create Private Threads, Manage Threads and Send Messages in Threads, and the support roles must be mentionable (or the bot needs Mention Everyone), because the mention is what lets the team in. Discord has no permissions per thread, so claims there never hide a ticket. Add people with `/ticket add`: anyone else who is not staff is removed within a few minutes, which needs the Server Members intent.

Staff turn `/ticket duty` on to receive new tickets of the types that assign automatically; the person with the fewest open tickets is next.

Keyword rules watch chat for whole words or phrases and offer or open a ticket. They also set a priority or tag on new tickets. Watching chat needs the Message Content intent.

A public transcript link lets anyone who has it read one conversation, without staff notes, for 1 to 30 days. Only a hash of the link is stored, and staff can turn links off at any time.

Transcripts download as HTML, text or Markdown and never include staff notes. Copies of images are kept only if the type asks for it, up to 3 MB each and 6 MB per ticket. To mention support roles that are not mentionable, the bot needs Mention Everyone.

## Behaviour worth knowing

- Dashboard access: Manage Server gives every page. Moderator roles see cases, reports and appeals. Support roles see their own ticket types. Banned members can appeal at `/appeals`.
- Page reads may reuse a permission check for 20 seconds. Every change checks again.
- Protection starts in simulation mode. Turn that off once the log looks right.
- Anti-nuke, anti-spam windows and pending sign-ins are held in memory, per process.
- Sign-in attempts are limited per client address, so behind a proxy all visitors share one limit of 30 a minute.
- Settings saved in the dashboard reach the bot through PostgreSQL notifications, without a restart.
