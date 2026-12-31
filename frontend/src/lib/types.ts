export interface Folder {
  id: string;
  parent_id: string | null;
  name: string;
  rel_path: string;
  created_at: string;
  updated_at: string;
  paper_count: number;
}

export interface FolderNode extends Folder {
  children: FolderNode[];
}

export interface Tag {
  id: string;
  name: string;
  color: string;
  created_at: string;
}

export interface TagWithCount extends Tag {
  paper_count: number;
}

export interface Paper {
  id: string;
  folder_id: string | null;
  title: string;
  authors: string;
  year: number | null;
  source_url: string | null;
  file_stem: string;
  pdf_rel_path: string;
  note_rel_path: string;
  file_size: number;
  page_count: number | null;
  last_read_page: number;
  sort_order: number;
  converted_md_rel_path: string | null;
  conversion_status: 'none' | 'pending' | 'done' | 'failed';
  created_at: string;
  updated_at: string;
}

export interface PaperSummary extends Paper {
  tags: Tag[];
  has_note: boolean;
  link_count: number;
}

export interface PaperLinkView {
  id: string;
  source_paper_id: string;
  target_paper_id: string;
  relation_type: string;
  note: string;
  bidirectional: boolean;
  created_at: string;
  peer_paper_id: string;
  peer_title: string;
  direction: 'outgoing' | 'incoming' | 'bidirectional';
}

export interface PaperDetail extends Paper {
  tags: Tag[];
  links: PaperLinkView[];
  has_note: boolean;
}

export interface NoteResponse {
  paper_id: string;
  note_rel_path: string;
  content: string;
  exists: boolean;
}

export interface GraphNode {
  id: string;
  title: string;
  authors: string;
  year: number | null;
  folder_id: string | null;
  tags: Tag[];
  link_count: number;
}

export interface GraphEdge {
  id: string;
  source: string;
  target: string;
  relation_type: string;
  note: string;
  bidirectional: boolean;
}

export interface GraphResponse {
  nodes: GraphNode[];
  edges: GraphEdge[];
}

export interface SyncReport {
  folders_added: number;
  papers_added: number;
  papers_removed: number;
  folders_removed: number;
}

export type ActiveView = 'library' | 'reader' | 'graph';

export const RELATION_TYPES = [
  { value: 'cites', label: 'Cites (引用)' },
  { value: 'extends', label: 'Extends (扩展)' },
  { value: 'related', label: 'Related (相关)' },
  { value: 'contrasts', label: 'Contrasts (对比)' },
  { value: 'uses', label: 'Uses (使用)' },
] as const;

export const TAG_COLORS = [
  '#6366f1',
  '#0ea5e9',
  '#10b981',
  '#f59e0b',
  '#ef4444',
  '#ec4899',
  '#8b5cf6',
  '#64748b',
];
