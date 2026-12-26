ALTER TABLE tickets ADD COLUMN priority int NOT NULL DEFAULT 1 CHECK (priority BETWEEN 0 AND 3);
CREATE TABLE ticket_events (
  id bigserial PRIMARY KEY, ticket_id bigint NOT NULL REFERENCES tickets(id) ON DELETE CASCADE,
  actor_id text NOT NULL, en text NOT NULL, ar text NOT NULL, at bigint NOT NULL);
CREATE INDEX ON ticket_events (ticket_id, id);
CREATE TABLE ticket_notes (
  id bigserial PRIMARY KEY, ticket_id bigint NOT NULL REFERENCES tickets(id) ON DELETE CASCADE,
  author_id text NOT NULL, body text NOT NULL, at bigint NOT NULL);
CREATE INDEX ON ticket_notes (ticket_id, id);
CREATE TABLE saved_replies (
  id bigserial PRIMARY KEY, guild_id text NOT NULL, name text NOT NULL, body text NOT NULL,
  UNIQUE (guild_id, name));
CREATE TABLE ticket_blocks (
  guild_id text NOT NULL, user_id text NOT NULL, reason text NOT NULL, actor_id text NOT NULL,
  at bigint NOT NULL, PRIMARY KEY (guild_id, user_id));
