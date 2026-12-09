-- 0015_action_source_links.sql
-- Attach optional source permalink (`source_url`) and short display label (`source_label`)
-- to action_items so tasks collected from Slack, Gmail, Docs, Granola, or Trackers link directly to their source context.

ALTER TABLE action_items ADD COLUMN source_url TEXT;
ALTER TABLE action_items ADD COLUMN source_label TEXT;
