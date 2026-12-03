-- Migration 0003: Support multiple Markdown briefs per company/candidate deep_brief

CREATE TABLE IF NOT EXISTS deep_brief_docs (
    deep_brief_id INTEGER NOT NULL REFERENCES deep_briefs(id) ON DELETE CASCADE,
    doc_id INTEGER NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
    sort_order INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (deep_brief_id, doc_id)
);
CREATE INDEX IF NOT EXISTS idx_deep_brief_docs_brief ON deep_brief_docs(deep_brief_id, sort_order ASC, doc_id DESC);

-- Backfill any existing single doc_id links
INSERT OR IGNORE INTO deep_brief_docs (deep_brief_id, doc_id, sort_order)
SELECT id, doc_id, 0 FROM deep_briefs WHERE doc_id IS NOT NULL;
