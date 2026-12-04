-- Migration 0006: Free-form search guidance on all Watchlist items (Deals, Projects & Topics)

ALTER TABLE tracked_topics ADD COLUMN search_guidance TEXT NOT NULL DEFAULT '';
