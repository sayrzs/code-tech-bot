ALTER TABLE ticket_types ADD COLUMN options jsonb NOT NULL DEFAULT '{}';
ALTER TABLE panels ADD COLUMN buttons boolean NOT NULL DEFAULT false;
ALTER TABLE tickets
  ADD COLUMN waiting text NOT NULL DEFAULT 'staff' CHECK (waiting IN ('staff', 'member')),
  ADD COLUMN tags text[] NOT NULL DEFAULT '{}',
  ADD COLUMN opened_by text,
  ADD COLUMN closed_by text,
  ADD COLUMN request_reason text,
  ADD COLUMN close_due bigint,
  ADD COLUMN merged_into bigint REFERENCES tickets(id),
  ADD COLUMN reopened int NOT NULL DEFAULT 0;
CREATE INDEX ON tickets (guild_id, opener_id);
CREATE TABLE transcript_images (
  ticket_id bigint NOT NULL REFERENCES transcripts(ticket_id) ON DELETE CASCADE,
  id text NOT NULL, kind text NOT NULL, data bytea NOT NULL, PRIMARY KEY (ticket_id, id));
