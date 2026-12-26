CREATE TABLE forms (
  id bigserial PRIMARY KEY, guild_id text NOT NULL, title text NOT NULL, description text NOT NULL,
  accent int NOT NULL, questions text[] NOT NULL, channel_id text NOT NULL, message_id text,
  review_channel_id text NOT NULL, reviewer_roles text[] NOT NULL, accept_role text,
  cooldown_days int NOT NULL, enabled boolean NOT NULL, revision int NOT NULL DEFAULT 1);
CREATE INDEX ON forms (guild_id);
CREATE TABLE applications (
  id bigserial PRIMARY KEY, guild_id text NOT NULL, form_id bigint NOT NULL REFERENCES forms(id) ON DELETE CASCADE,
  user_id text NOT NULL, answers jsonb NOT NULL DEFAULT '[]',
  status text NOT NULL DEFAULT 'draft' CHECK (status IN ('draft','open','accepted','denied')),
  reviewer_id text, decision text NOT NULL DEFAULT '', message_id text, at bigint NOT NULL);
CREATE UNIQUE INDEX ON applications (form_id, user_id) WHERE status IN ('draft','open');
CREATE INDEX ON applications (guild_id, id);
