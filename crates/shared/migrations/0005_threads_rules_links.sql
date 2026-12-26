ALTER TABLE tickets ADD COLUMN thread boolean NOT NULL DEFAULT false;
CREATE TABLE ticket_duty (
  guild_id text NOT NULL, user_id text NOT NULL, since bigint NOT NULL, last_at bigint NOT NULL DEFAULT 0,
  PRIMARY KEY (guild_id, user_id));
CREATE TABLE keyword_rules (
  id bigserial PRIMARY KEY, guild_id text NOT NULL, type_id bigint NOT NULL REFERENCES ticket_types(id) ON DELETE CASCADE,
  words text[] NOT NULL, channels text[] NOT NULL DEFAULT '{}',
  action text NOT NULL CHECK (action IN ('none', 'offer', 'open')),
  priority int CHECK (priority BETWEEN 0 AND 3), tag text NOT NULL DEFAULT '',
  enabled boolean NOT NULL DEFAULT true, revision int NOT NULL DEFAULT 1);
CREATE INDEX ON keyword_rules (guild_id);
CREATE TABLE transcript_links (
  token_hash bytea PRIMARY KEY, ticket_id bigint NOT NULL REFERENCES tickets(id) ON DELETE CASCADE,
  created_by text NOT NULL, expires_at bigint NOT NULL);
CREATE INDEX ON transcript_links (ticket_id);
