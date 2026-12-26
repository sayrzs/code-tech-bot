# Verification status

What has been checked for each module, and what has not. Nothing here has run against real Discord: every Discord call in tests goes to an in-memory stand-in.

| Module | Automated evidence | Not covered by tests |
| --- | --- | --- |
| Commands | `every_command_is_handled`, manifest tests | Registration against Discord |
| Tickets | `ticket_lifecycle`, `lost_responses_and_missing_permissions`, transcript and escaping checks in `web.rs` | Real channel permissions, file delivery |
| Ticket desk (priority, notes, replies, saved replies, block list, timeline) | `support_desk_is_private_to_the_team`, `landing_status_and_ticket_desk` | Replies and priority menu against real Discord |
| Landing and status pages | `landing_status_and_ticket_desk`, browser checks | Presence shown by real Discord |
| Moderation | `moderation_rules`, `purge_and_lockdown`, case and appeal flow in `web.rs` | |
| Protection | `replayed_events_have_one_effect`, rate window tests, simulation in the browser | Live raid or nuke, AutoMod rule creation |
| Roles and verification | `roles_and_verification_reject_privileged`, hierarchy tests | Publishing from the dashboard |
| Giveaways | Drawing once in `replayed_events_have_one_effect` | Entry buttons, reroll, dashboard forms |
| Welcome, suggestions, badges, rewards | Command handling only | Delivery, voting, reward grants, dashboard forms |
| Levels and rank cards | Level maths, both languages render, Redis cooldown | Avatar download |
| Settings and sync | `settings_revisions_and_isolation`, `a_save_reaches_a_separate_bot_process` | |
| Sign-in and access | State mismatch, replay, CSRF, origin, guild isolation, delegated staff, write limit | Discord's real OAuth server, token refresh |
| Gateway | | Connecting, resuming, sharding |

Browser checks (Chromium, run by hand against the demo server): save and reload, stale save keeps the draft, unsaved-changes prompt, retry after going offline, transcript download, mobile preview tab and menu, Arabic right-to-left layout, no horizontal overflow at 360 px on the cases page. Landing stage autoplay, step buttons and reduced motion, saved reply fill and send, typed note kept across the live refresh.

Performance has not been load tested.
