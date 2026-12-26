CREATE TABLE guilds (guild_id text PRIMARY KEY, name text NOT NULL, installed boolean NOT NULL DEFAULT true);
CREATE TABLE bot_status (id int PRIMARY KEY, shards int NOT NULL, intents bigint NOT NULL, heartbeat_at bigint NOT NULL);
CREATE TABLE settings (
  guild_id text NOT NULL, module text NOT NULL, data jsonb NOT NULL, revision int NOT NULL,
  PRIMARY KEY (guild_id, module));
CREATE TABLE config_history (
  id bigserial PRIMARY KEY, guild_id text NOT NULL, module text NOT NULL, revision int NOT NULL,
  actor_id text NOT NULL, before jsonb NOT NULL, after jsonb NOT NULL, at bigint NOT NULL);
CREATE INDEX ON config_history (guild_id, id DESC);
CREATE TABLE audit (
  id bigserial PRIMARY KEY, guild_id text NOT NULL, actor_id text NOT NULL, action text NOT NULL,
  target text NOT NULL, at bigint NOT NULL);
CREATE INDEX ON audit (guild_id, id DESC);
CREATE TABLE counters (guild_id text NOT NULL, kind text NOT NULL, value bigint NOT NULL, PRIMARY KEY (guild_id, kind));
CREATE TABLE processed (key text PRIMARY KEY, at bigint NOT NULL);
CREATE INDEX ON processed (at);
CREATE TABLE jobs (
  id bigserial PRIMARY KEY, kind text NOT NULL, guild_id text NOT NULL, dedupe text NOT NULL UNIQUE,
  target bigint NOT NULL, run_at bigint NOT NULL, leased_until bigint NOT NULL DEFAULT 0,
  attempts int NOT NULL DEFAULT 0, last_error text, done boolean NOT NULL DEFAULT false);
CREATE INDEX ON jobs (run_at) WHERE NOT done;

CREATE TABLE ticket_types (
  id bigserial PRIMARY KEY, guild_id text NOT NULL, name text NOT NULL, description text NOT NULL DEFAULT '',
  category_id text NOT NULL, staff_roles text[] NOT NULL, log_channel_id text, accent int NOT NULL,
  questions text[] NOT NULL DEFAULT '{}', enabled boolean NOT NULL DEFAULT true, max_open int NOT NULL DEFAULT 1,
  cooldown_secs int NOT NULL DEFAULT 60, inactivity_hours int NOT NULL DEFAULT 0,
  retention_days int NOT NULL DEFAULT 30, revision int NOT NULL DEFAULT 1,
  UNIQUE (guild_id, name));
CREATE TABLE panels (
  id bigserial PRIMARY KEY, guild_id text NOT NULL, title text NOT NULL, body text NOT NULL, accent int NOT NULL,
  type_ids bigint[] NOT NULL, channel_id text NOT NULL, message_id text, revision int NOT NULL DEFAULT 1);
CREATE INDEX ON panels (guild_id);
CREATE TABLE tickets (
  id bigserial PRIMARY KEY, guild_id text NOT NULL, number bigint NOT NULL,
  type_id bigint NOT NULL REFERENCES ticket_types(id), opener_id text NOT NULL, channel_id text,
  status text NOT NULL, slot int NOT NULL, claimed_by text, answers jsonb NOT NULL,
  close_reason text, rating int, rating_comment text,
  created_at bigint NOT NULL, closed_at bigint, first_response_at bigint,
  last_activity_at bigint NOT NULL, warned_at bigint,
  UNIQUE (guild_id, number));
CREATE UNIQUE INDEX tickets_open_slot ON tickets (guild_id, opener_id, type_id, slot)
  WHERE status IN ('pending', 'open', 'uncertain');
CREATE INDEX ON tickets (guild_id, status, id DESC);
CREATE INDEX ON tickets (channel_id);
CREATE TABLE ticket_participants (
  ticket_id bigint NOT NULL REFERENCES tickets(id) ON DELETE CASCADE, user_id text NOT NULL,
  PRIMARY KEY (ticket_id, user_id));
CREATE TABLE transcripts (
  ticket_id bigint PRIMARY KEY REFERENCES tickets(id) ON DELETE CASCADE, guild_id text NOT NULL,
  messages jsonb NOT NULL, complete boolean NOT NULL, expires_at bigint NOT NULL);
CREATE INDEX ON transcripts (expires_at);

CREATE TABLE cases (
  id bigserial PRIMARY KEY, guild_id text NOT NULL, number bigint NOT NULL, public_ref text NOT NULL UNIQUE,
  kind text NOT NULL, actor_id text NOT NULL, target_id text NOT NULL, reason text NOT NULL,
  status text NOT NULL, created_at bigint NOT NULL, expires_at bigint, linked_case bigint,
  notified boolean NOT NULL DEFAULT false, outcome text NOT NULL DEFAULT '',
  UNIQUE (guild_id, number));
CREATE INDEX ON cases (guild_id, target_id, id DESC);
CREATE TABLE reports (
  id bigserial PRIMARY KEY, guild_id text NOT NULL, number bigint NOT NULL, reporter_id text NOT NULL,
  target_id text NOT NULL, reason text NOT NULL, evidence text NOT NULL DEFAULT '',
  status text NOT NULL DEFAULT 'open', assignee_id text, notes text NOT NULL DEFAULT '',
  created_at bigint NOT NULL, revision int NOT NULL DEFAULT 1, UNIQUE (guild_id, number));
CREATE TABLE appeals (
  id bigserial PRIMARY KEY, guild_id text NOT NULL, case_id bigint NOT NULL UNIQUE REFERENCES cases(id),
  user_id text NOT NULL, statement text NOT NULL, status text NOT NULL DEFAULT 'open', assignee_id text,
  notes text NOT NULL DEFAULT '', decision text NOT NULL DEFAULT '', created_at bigint NOT NULL,
  revision int NOT NULL DEFAULT 1);
CREATE INDEX ON appeals (user_id);
CREATE TABLE confirmations (
  id text PRIMARY KEY, guild_id text NOT NULL, actor_id text NOT NULL, action jsonb NOT NULL,
  expires_at bigint NOT NULL);
CREATE TABLE lock_state (
  guild_id text NOT NULL, channel_id text NOT NULL, had_overwrite boolean NOT NULL,
  prev_allow bigint NOT NULL, prev_deny bigint NOT NULL, PRIMARY KEY (guild_id, channel_id));

CREATE TABLE protection_log (
  id bigserial PRIMARY KEY, guild_id text NOT NULL, kind text NOT NULL, actor_id text NOT NULL,
  detail text NOT NULL, response text NOT NULL, simulated boolean NOT NULL, at bigint NOT NULL);
CREATE INDEX ON protection_log (guild_id, id DESC);

CREATE TABLE role_panels (
  id bigserial PRIMARY KEY, guild_id text NOT NULL, title text NOT NULL, body text NOT NULL,
  multiple boolean NOT NULL, role_ids text[] NOT NULL, channel_id text NOT NULL, message_id text,
  revision int NOT NULL DEFAULT 1);
CREATE INDEX ON role_panels (guild_id);

CREATE TABLE xp (
  guild_id text NOT NULL, user_id text NOT NULL, xp bigint NOT NULL, messages bigint NOT NULL,
  last_xp_at bigint NOT NULL, PRIMARY KEY (guild_id, user_id));
CREATE INDEX ON xp (guild_id, xp DESC);
CREATE TABLE xp_weekly (
  guild_id text NOT NULL, week bigint NOT NULL, user_id text NOT NULL, xp bigint NOT NULL,
  PRIMARY KEY (guild_id, week, user_id));
CREATE INDEX ON xp_weekly (guild_id, week, xp DESC);
CREATE TABLE level_rewards (guild_id text NOT NULL, level int NOT NULL, role_id text NOT NULL, PRIMARY KEY (guild_id, role_id));
CREATE TABLE badges (
  id bigserial PRIMARY KEY, guild_id text NOT NULL, name text NOT NULL, description text NOT NULL,
  metric text NOT NULL, threshold bigint NOT NULL, UNIQUE (guild_id, name));
CREATE TABLE user_badges (
  badge_id bigint NOT NULL REFERENCES badges(id) ON DELETE CASCADE, guild_id text NOT NULL, user_id text NOT NULL,
  PRIMARY KEY (badge_id, user_id));
CREATE INDEX ON user_badges (guild_id, user_id);
CREATE TABLE backgrounds (guild_id text PRIMARY KEY, mime text NOT NULL, data bytea NOT NULL);

CREATE TABLE giveaways (
  id bigserial PRIMARY KEY, guild_id text NOT NULL, channel_id text NOT NULL, message_id text,
  host_id text NOT NULL, prize text NOT NULL, winners int NOT NULL, ends_at bigint NOT NULL,
  required_role text, status text NOT NULL DEFAULT 'open', drawn text[] NOT NULL DEFAULT '{}');
CREATE INDEX ON giveaways (guild_id, id DESC);
CREATE TABLE giveaway_entries (
  giveaway_id bigint NOT NULL REFERENCES giveaways(id) ON DELETE CASCADE, user_id text NOT NULL,
  PRIMARY KEY (giveaway_id, user_id));
CREATE TABLE suggestions (
  id bigserial PRIMARY KEY, guild_id text NOT NULL, number bigint NOT NULL, author_id text NOT NULL,
  body text NOT NULL, status text NOT NULL DEFAULT 'open', staff_note text NOT NULL DEFAULT '',
  channel_id text NOT NULL, message_id text, created_at bigint NOT NULL, UNIQUE (guild_id, number));
CREATE TABLE suggestion_votes (
  suggestion_id bigint NOT NULL REFERENCES suggestions(id) ON DELETE CASCADE, user_id text NOT NULL,
  value int NOT NULL, PRIMARY KEY (suggestion_id, user_id));

CREATE TABLE sessions (
  id_hash bytea PRIMARY KEY, user_id text NOT NULL, username text NOT NULL, token bytea NOT NULL,
  csrf text NOT NULL, expires_at bigint NOT NULL);
CREATE INDEX ON sessions (expires_at);
