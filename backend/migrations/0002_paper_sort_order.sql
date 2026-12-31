-- Add persistent custom sort order for papers
ALTER TABLE papers ADD COLUMN sort_order INTEGER NOT NULL DEFAULT 0;

-- Initialize existing papers with deterministic sequential sort_order
WITH ordered AS (
    SELECT id, ROW_NUMBER() OVER (ORDER BY updated_at DESC, created_at DESC) - 1 AS rn
    FROM papers
)
UPDATE papers
SET sort_order = (SELECT rn FROM ordered WHERE ordered.id = papers.id);

CREATE INDEX IF NOT EXISTS idx_papers_sort_order ON papers(sort_order);
