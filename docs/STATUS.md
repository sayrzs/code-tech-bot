# Verification status

What has been checked for each module, and what has not. Nothing here has run against real Discord: every Discord call in tests goes to an in-memory stand-in.

| Module | Automated evidence | Not covered by tests |
| --- | --- | --- |
| Commands | `every_command_is_handled`, manifest tests | Registration against Discord |
| Tickets | `ticket_lifecycle`, `lost_responses_and_missing_permissions`, transcript and escaping checks in `web.rs` | Real channel permissions, file delivery |
| Ticket desk (priority, notes, replies, saved replies, block list, timeline) | `support_desk_is_private_to_the_team`, `site_health_and_ticket_desk` | Replies and priority menu against real Discord |
| Landing and status pages | `site_health_and_ticket_desk`, browser checks | Presence shown by real Discord |
| Ticket workflow: claim privacy, moving, merging, close requests, ratings by message, role loss, leavers | `claims_can_be_private_and_tickets_can_move`, `closing_is_asked_confirmed_and_rated_by_message`, `duplicates_merge_and_leavers_are_closed`, `support_hours_cross_midnight_and_days`, browser checks | Everything in real Discord, image copies |
| Private threads, duty, keyword rules, public transcript links | `tickets_live_in_private_threads`, `keywords_and_duty_sort_new_tickets`, `public_links_expire_and_can_be_turned_off`, `whole_words_and_phrases_match`, browser checks | Everything in real Discord, above all who a role mention adds to a thread |
| Applications and question types | `applications_from_form_to_role`, `lines_become_checked_questions`, `every_kind_fits_a_modal`, browser checks | File uploads and long forms in real Discord |
| Moderation | `moderation_rules`, `purge_and_lockdown`, case and appeal flow in `web.rs` | |
| Protection | `replayed_events_have_one_effect`, rate window tests, simulation in the browser | Live raid or nuke, AutoMod rule creation |
| Roles and verification | `roles_and_verification_reject_privileged`, hierarchy tests | Publishing from the dashboard |
| Giveaways | Drawing once in `replayed_events_have_one_effect`, `giveaway_form_entries_and_leaving`, ending from the dashboard in the browser | Reroll, delivery in real Discord |
| Welcome, suggestions, badges, rewards | Command handling only | Delivery, voting, reward grants, dashboard forms |
| Levels and rank cards | Level maths, both languages render, Redis cooldown | Avatar download |
| Settings and sync | `settings_revisions_and_isolation`, `a_save_reaches_a_separate_bot_process` | |
| Sign-in and access | State mismatch, replay, CSRF, origin, guild isolation, delegated staff, write limit | Discord's real OAuth server, token refresh |
| Gateway | | Connecting, resuming, sharding |

Browser checks (Chromium, run by hand against the demo server and the production build of the site): all 18 dashboard views load in English and Arabic without script errors and without horizontal overflow at 360 px. Save and reload, stale save refused with the draft kept, retry after losing the connection, unsaved-changes prompt, live preview, claim, reply, saved reply, priority, close, transcript download, typed note kept across the live refresh, search palette, sidebar, quick actions, simulation, case creation, language switch, sign-out, return to the page after sign-in, reduced motion.

These browser checks are not part of CI, and Firefox and Safari were not tried.

Performance has not been load tested.
