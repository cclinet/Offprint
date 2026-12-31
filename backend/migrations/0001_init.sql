-- 多级目录（与磁盘真实文件夹一一对应）
CREATE TABLE IF NOT EXISTS folders (
    id          TEXT PRIMARY KEY,
    parent_id   TEXT NULL REFERENCES folders(id) ON DELETE CASCADE,
    name        TEXT NOT NULL,
    rel_path    TEXT NOT NULL UNIQUE,
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);

-- 论文元数据
CREATE TABLE IF NOT EXISTS papers (
    id                    TEXT PRIMARY KEY,
    folder_id             TEXT NULL REFERENCES folders(id) ON DELETE CASCADE,
    title                 TEXT NOT NULL,
    authors               TEXT NOT NULL DEFAULT '',
    year                  INTEGER NULL,
    source_url            TEXT NULL,
    file_stem             TEXT NOT NULL,
    pdf_rel_path          TEXT NOT NULL UNIQUE,
    note_rel_path         TEXT NOT NULL,
    file_size             INTEGER NOT NULL DEFAULT 0,
    page_count            INTEGER NULL,
    last_read_page        INTEGER NOT NULL DEFAULT 1,
    -- 未来 PDF 转 Markdown 预留字段
    converted_md_rel_path TEXT NULL,
    conversion_status     TEXT NOT NULL DEFAULT 'none'
        CHECK (conversion_status IN ('none', 'pending', 'done', 'failed')),
    created_at            TEXT NOT NULL,
    updated_at            TEXT NOT NULL
);

-- 标签
CREATE TABLE IF NOT EXISTS tags (
    id          TEXT PRIMARY KEY,
    name        TEXT NOT NULL UNIQUE,
    color       TEXT NOT NULL DEFAULT '#6366f1',
    created_at  TEXT NOT NULL
);

-- 论文-标签多对多关联
CREATE TABLE IF NOT EXISTS paper_tags (
    paper_id    TEXT NOT NULL REFERENCES papers(id) ON DELETE CASCADE,
    tag_id      TEXT NOT NULL REFERENCES tags(id) ON DELETE CASCADE,
    PRIMARY KEY (paper_id, tag_id)
);

-- 论文间有向连接关系
CREATE TABLE IF NOT EXISTS paper_links (
    id              TEXT PRIMARY KEY,
    source_paper_id TEXT NOT NULL REFERENCES papers(id) ON DELETE CASCADE,
    target_paper_id TEXT NOT NULL REFERENCES papers(id) ON DELETE CASCADE,
    relation_type   TEXT NOT NULL DEFAULT 'related',
    note            TEXT NOT NULL DEFAULT '',
    created_at      TEXT NOT NULL,
    CHECK (source_paper_id != target_paper_id),
    UNIQUE (source_paper_id, target_paper_id, relation_type)
);

-- 未来论文翻译预留表（支持同一篇论文多目标语言及多输出格式）
CREATE TABLE IF NOT EXISTS paper_translations (
    id              TEXT PRIMARY KEY,
    paper_id        TEXT NOT NULL REFERENCES papers(id) ON DELETE CASCADE,
    target_lang     TEXT NOT NULL,
    format          TEXT NOT NULL DEFAULT 'markdown'
        CHECK (format IN ('markdown', 'pdf')),
    output_rel_path TEXT NULL,
    status          TEXT NOT NULL DEFAULT 'none'
        CHECK (status IN ('none', 'pending', 'done', 'failed')),
    error_message   TEXT NULL,
    created_at      TEXT NOT NULL,
    updated_at      TEXT NOT NULL,
    UNIQUE (paper_id, target_lang, format)
);

CREATE INDEX IF NOT EXISTS idx_folders_parent ON folders(parent_id);
CREATE INDEX IF NOT EXISTS idx_papers_folder ON papers(folder_id);
CREATE INDEX IF NOT EXISTS idx_links_source ON paper_links(source_paper_id);
CREATE INDEX IF NOT EXISTS idx_links_target ON paper_links(target_paper_id);
CREATE INDEX IF NOT EXISTS idx_translations_paper ON paper_translations(paper_id);
