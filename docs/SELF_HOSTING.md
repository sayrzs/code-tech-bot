# Self-host Guild Desk

[Back to Guild Desk](../README.md) · [Configuration reference](REFERENCE.md) · [Verification status](STATUS.md)

Guild Desk runs two programs: the Rust bot/API and the Next.js website. PostgreSQL is required; Redis is optional. You need your own Discord application.

## Host with Code Tech

[Code Tech](https://tech-code.dev/home) is the recommended hosting option for this project. You can use a compatible Linux server or container with the panel's file manager, console and domain tools.

**Before ordering:** check [plans](https://tech-code.dev/plans) and confirm your chosen runtime can execute x86-64 Linux binaries built on Ubuntu 24.04 and run Node.js 22. A PostgreSQL 16+ database must be reachable from the container. For a single-container setup, confirm that two cooperating processes and an assigned web port are supported. The full stack has not been sized against live Code Tech plans; do not assume a 256 MB free plan is enough. A VPS with the required runtime is another option.

1. Create a server on Code Tech with an appropriate Linux runtime. In a restricted container, ensure the necessary runtimes and database are available before proceeding.
2. Allocate a website port in the panel. Where domains are enabled, configure an HTTPS domain for that port; set `DASHBOARD_URL` to that exact public origin.
3. Upload the verified application release (see below), configure your Discord application and PostgreSQL, and run the bot and website together under the panel's process supervisor or a supported startup setup.
4. Keep the Rust API private on loopback port 8080 and expose only the Next.js website on the assigned port. The site forwards the API and auth requests.
5. Open the HTTPS site, sign in to your test guild and verify a real ticket lifecycle before inviting other servers.

The panel's existing bot templates are separate projects; a dedicated one-click Guild Desk template is not assumed here. This guide describes how to deploy the published application package. A live Code Tech installation has not been verified by these docs.

## 1. Prepare Discord and PostgreSQL

- In the [Discord Developer Portal](https://discord.com/developers/applications), create an application and bot.
- Enable Server Members and Message Content intents if you intend to use member-event automation and message-based protection. See [Discord setup](REFERENCE.md#discord-application-setup) for the permissions.
- Add `https://YOUR-DASHBOARD/auth/discord/callback` as the OAuth2 redirect URI, replacing the example host with the actual domain. The redirect must match exactly. Set the bot role above roles it manages.
- Provision PostgreSQL 16 or newer, with a dedicated database and user that can create/apply the schema. Use a restricted database route and the provider's recommended TLS connection parameters for remote connections. Do not expose a PostgreSQL port publicly just to run the bot.

## 2. Download the application

Choose a build from [GitHub Releases](https://github.com/sayrzs/code-tech-bot/releases) and download both assets from the **same** release: `app.tar.gz` and `app.sha256`.

From a directory containing the two files, on a compatible Linux machine:

```sh
printf '%s  app.tar.gz\n' "$(cat app.sha256)" | sha256sum -c -
mkdir -p app
tar -xzf app.tar.gz -C app
```

Proceed only when the checksum prints OK. The archive provides `app/guild-desk` and `app/site/server.js` (with its standalone web dependencies). It does not contain Node.js or PostgreSQL. Use Node.js 22 and a compatible x86-64 Linux runtime; if the binary is incompatible, build from source.

## 3. Configure

Create a protected `.env` inside the app directory using the values below, with your own secrets. Do not upload a configured file to GitHub, screenshots or support channels. Use a dedicated random session secret of at least 32 characters.

```dotenv
DISCORD_TOKEN=
OWNER_ID=
DISCORD_CLIENT_SECRET=
DASHBOARD_URL=https://YOUR-DASHBOARD
DATABASE_URL=
SESSION_SECRET=
HOST=127.0.0.1
PORT=8080
```

The owner ID is your Discord user ID, not your application ID. `DATABASE_URL` must be your configured database URI. `DISCORD_CLIENT_SECRET` enables dashboard sign-in. For local development only, the dashboard may be `http://localhost:3000`. Refer to [all configuration variables](REFERENCE.md#configuration).

For a shell deployment (with a shell-compatible `.env` you own and have reviewed):

```sh
cd app
chmod 600 .env
chmod +x guild-desk
set -a
. ./.env
set +a
./guild-desk migrate
```

To test command registration against a disposable guild, set `GUILD_ID` to that guild's ID and run `./guild-desk register-guild` followed by `./guild-desk check`. Only run `./guild-desk register-global` when ready to register globally for your application.

## 4. Start each service

Use your existing supervisor to start the two processes in the app directory. Load the environment only for the bot/API:

```sh
./guild-desk serve
```

For Code Tech's panel, the web process should listen on the assigned port (`SERVER_PORT` where the panel provides it). For an ordinary VPS with a local reverse proxy, use port 3000 and a loopback listener.

```sh
HOSTNAME=0.0.0.0 PORT="${SERVER_PORT:-3000}" API_URL=http://127.0.0.1:8080 node site/server.js
```

If running manually, load the bot's environment in its own process and **do not** expose Discord or database secrets to the website process. For a VPS reverse proxy, use `HOSTNAME=127.0.0.1` instead and terminate HTTPS there. Ensure the website process can reach the bot/API on loopback; if deploying different containers, configure a private internal network and update `API_URL` and API binding accordingly.

Do not run two competing bot instances with the same shard IDs. Use a supervisor that stops/restarts both processes on failure. A Code Tech single-command environment requires a suitable supervisor or complete prepared starter package; don't assume the application archive itself is independently bootable.

### Existing one-server starter

The repository's `host/` crate starts the database, bot and site from an existing **prepared runtime bundle** (`runtime.tar.gz` with the required Node/PostgreSQL binaries and site). It accepts the panel's `SERVER_PORT` or an explicit `SITE_PORT`. The current CI publishes the app archive and checksum, **not** the complete first-install starter bundle. Only use this path if you already have a compatible starter bundle. See the [one-server hosting reference](REFERENCE.md#one-server-hosting).

### Build from source instead

```sh
git clone https://github.com/sayrzs/code-tech-bot.git
cd code-tech-bot
(cd web && npm ci && npm run build)
cargo build --release --locked -p guild-dashboard
```

The resulting bot is `target/release/guild-desk` and web entry is `web/.next/standalone/server.js`. Configure and start them as described in the [reference](REFERENCE.md#run).

## 5. Check the deployment

- Check the console for database migration success, Discord readiness and web startup.
- In the test guild, sign in as a manager and then as a support-role user. Verify opening, claiming, dashboard reply, closing and transcript download.
- Verify that an unrelated member cannot read a private ticket or staff note. Revoke any test transcript links.
- Confirm the HTTPS public origin and callback, and restart both processes once to verify persistent settings.

Automated status is in [STATUS.md](STATUS.md). These are acceptance checks to perform on your own deployment, not claims that the current build was tested against real Discord.

## Updates and recovery

Keep a copy of the previous release and take an independent PostgreSQL backup before changing versions. Use the provider's supported backup/restore method, or `pg_dump` as explained in the [reference](REFERENCE.md#upgrade-and-rollback). Verify you can restore to a separate empty database. The starter's local snapshot does not back up external PostgreSQL, and an interrupted update is not guaranteed atomic.

Migrations are forward-only; a rollback may require restoring the pre-upgrade database. Test updates in a disposable instance first, especially before running an automatic upgrade on a live support desk.
