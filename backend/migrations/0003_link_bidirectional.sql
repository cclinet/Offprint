-- Support bidirectional paper links (0 = directed A -> B, 1 = bidirectional A <-> B)
ALTER TABLE paper_links ADD COLUMN bidirectional INTEGER NOT NULL DEFAULT 0;
