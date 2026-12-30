# Guild Desk

**Discord support, without leaving your team’s workflow.**

A self-hosted Discord bot and web dashboard built in Rust on [Tidewire](https://github.com/sayrzs/discord-library). Run your ticket desk, moderation, community tools and levels in English or Arabic, with your own Discord application and database.

[Deploy on Code Tech](docs/SELF_HOSTING.md#host-with-code-tech) · [Download a build](https://github.com/sayrzs/code-tech-bot/releases) · [Configuration reference](docs/REFERENCE.md) · [Verification status](docs/STATUS.md)

![Guild Desk ticket detail: conversation, assignee, priority and private staff notes](docs/screenshots/ticket-detail.png)

*Ticket desk shown with sample data from the development demo.*

## What you can do

| Support desk | Moderation & safety | Community |
| --- | --- | --- |
| Ticket panels, forms, priorities and assignments | Cases, reports, appeals and moderation actions | Welcome messages, roles and verification |
| Dashboard replies, saved responses and private staff notes | Protection rules with simulation mode | Giveaways, suggestions and level rewards |
| Move and merge tickets, ratings and transcripts | Staff roles, audit history and server permissions | English and Arabic interfaces, including RTL |

### Built for a support team

Claim a ticket, set its priority, reply from the web dashboard and leave internal notes that are not posted to Discord. Configure support hours, staff access, automatic assignment and closing behavior per ticket type. Export a transcript or create an expiring public transcript link.

### One dashboard, two languages

<table>
  <tr>
    <td><img src="docs/screenshots/overview.png" alt="Guild Desk overview in English" width="100%"></td>
    <td><img src="docs/screenshots/overview-arabic.png" alt="Guild Desk overview in Arabic" width="100%"></td>
  </tr>
  <tr><td>English overview</td><td>Arabic / RTL overview</td></tr>
</table>

[More screenshots](docs/screenshots) · [Ticket panel editor](docs/screenshots/ticket-panels.png) · [Public landing page](docs/screenshots/landing.png)

## Self-host Guild Desk

### Recommended host: Code Tech

[Code Tech](https://tech-code.dev/home) provides container-based hosting, file management, a live console, backups and custom domains where enabled. Deploy Guild Desk using a compatible Linux environment and your own Discord application.

[**Code Tech deployment guide**](docs/SELF_HOSTING.md#host-with-code-tech) · [Hosting plans](https://tech-code.dev/plans)

Guild Desk is not tied to one provider. You can also deploy it on a compatible VPS or Linux server. Code Tech plan availability and resource needs depend on the deployment; the free tier is not a verified fit for the bot, dashboard and database together.

### Download or build

- **Prebuilt Linux release:** download the application archive and its SHA-256 checksum from [Releases](https://github.com/sayrzs/code-tech-bot/releases). Supply Node.js 22 and PostgreSQL 16+ separately. The guide explains the launch commands.
- **Build from source:** Rust stable (edition 2024), Node.js 22 and PostgreSQL 16 or newer. Redis is optional.
- **Single-server starter:** the code in `host/` supports an existing prepared runtime bundle. The application's published archive is not that full bundle.

Start with the [step-by-step deployment guide](docs/SELF_HOSTING.md), then use the [configuration reference](docs/REFERENCE.md) for all variables, commands and ticket settings.

## Under the hood

```text
Discord <--> Guild Desk (Rust / Tidewire) <--> PostgreSQL
                   ^          |
                   |          +-- Redis (optional)
                   |
              Next.js dashboard <--> HTTPS browser
```

- Rust bot and API share one launcher; they can also run separately.
- PostgreSQL stores persistent state. Optional Redis shares rate limits and cooldowns across processes.
- Next.js/React serves the site and dashboard; authorization and writes are handled by the Rust API.
- Discord OAuth2, per-guild permissions, private staff notes and reduced-motion support.

## Project status

This is an early-stage project. Automated tests cover command handling, ticket workflows, permission checks, database migrations and simulated Discord interactions. The demo screenshots are not from a live production server. Real Discord OAuth, gateway, channel permissions and production load still need live validation.

[CI workflow](https://github.com/sayrzs/code-tech-bot/actions/workflows/ci.yml) · [What has been verified](docs/STATUS.md)

## Contribute and report issues

If you try Guild Desk, share reproducible issues, feature ideas or setup problems in [Issues](https://github.com/sayrzs/code-tech-bot/issues). Include your version, runtime and steps to reproduce; redact tokens, private ticket content and database credentials.

If Guild Desk is useful to you, starring the repository helps other developers discover it.
