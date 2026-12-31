import type {
  Folder,
  GraphResponse,
  NoteResponse,
  PaperDetail,
  PaperLinkView,
  PaperSummary,
  SyncReport,
  Tag,
  TagWithCount,
} from './types';

async function request<T>(path: string, init?: RequestInit): Promise<T> {
  const res = await fetch(path, {
    headers: {
      'Content-Type': 'application/json',
      ...(init?.headers ?? {}),
    },
    ...init,
  });

  if (!res.ok) {
    let message = `HTTP ${res.status}`;
    try {
      const data = await res.json();
      if (data?.error) message = data.error;
    } catch {
      // ignore non-JSON body
    }
    throw new Error(message);
  }

  if (res.status === 204) {
    return undefined as T;
  }
  return res.json() as Promise<T>;
}

export const api = {
  // Vault
  syncVault: () => request<SyncReport>('/api/vault/sync', { method: 'POST' }),

  // Folders
  listFolders: () => request<Folder[]>('/api/folders'),
  createFolder: (name: string, parent_id: string | null) =>
    request<Folder>('/api/folders', {
      method: 'POST',
      body: JSON.stringify({ name, parent_id }),
    }),
  updateFolder: (id: string, payload: { name?: string; parent_id?: string | null }) =>
    request<Folder>(`/api/folders/${id}`, {
      method: 'PATCH',
      body: JSON.stringify(payload),
    }),
  deleteFolder: (id: string, force = false) =>
    request<void>(`/api/folders/${id}?force=${force ? 'true' : 'false'}`, {
      method: 'DELETE',
    }),

  // Papers
  listPapers: (params?: {
    folder_id?: string | null;
    recursive?: boolean;
    tag_id?: string | null;
    q?: string;
  }) => {
    const search = new URLSearchParams();
    if (params?.folder_id) search.set('folder_id', params.folder_id);
    if (params?.recursive !== undefined) search.set('recursive', String(params.recursive));
    if (params?.tag_id) search.set('tag_id', params.tag_id);
    if (params?.q?.trim()) search.set('q', params.q.trim());
    const qs = search.toString();
    return request<PaperSummary[]>(`/api/papers${qs ? `?${qs}` : ''}`);
  },
  importPaperUrl: (payload: {
    url: string;
    folder_id: string | null;
    title?: string;
    authors?: string;
    year?: number | null;
    tag_ids?: string[];
  }) =>
    request<PaperDetail>('/api/papers/import-url', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  uploadPaper: async (payload: {
    file: File;
    folder_id: string | null;
    title?: string;
    authors?: string;
    year?: number | null;
    tag_ids?: string[];
  }) => {
    const form = new FormData();
    form.append('file', payload.file);
    if (payload.folder_id) form.append('folder_id', payload.folder_id);
    if (payload.title) form.append('title', payload.title);
    if (payload.authors) form.append('authors', payload.authors);
    if (payload.year) form.append('year', String(payload.year));
    if (payload.tag_ids?.length) form.append('tag_ids', JSON.stringify(payload.tag_ids));

    const res = await fetch('/api/papers/upload', {
      method: 'POST',
      body: form,
    });
    if (!res.ok) {
      let message = `HTTP ${res.status}`;
      try {
        const data = await res.json();
        if (data?.error) message = data.error;
      } catch {
        // ignore
      }
      throw new Error(message);
    }
    return res.json() as Promise<PaperDetail>;
  },
  getPaper: (id: string) => request<PaperDetail>(`/api/papers/${id}`),
  updatePaper: (
    id: string,
    payload: {
      title?: string;
      authors?: string;
      year?: number | null;
      folder_id?: string | null;
      file_stem?: string;
      last_read_page?: number;
    }
  ) =>
    request<PaperDetail>(`/api/papers/${id}`, {
      method: 'PATCH',
      body: JSON.stringify(payload),
    }),
  deletePaper: (id: string) =>
    request<void>(`/api/papers/${id}`, { method: 'DELETE' }),
  reorderPapers: (paper_ids: string[]) =>
    request<void>('/api/papers/reorder', {
      method: 'PUT',
      body: JSON.stringify({ paper_ids }),
    }),
  paperPdfUrl: (id: string) => `/api/papers/${id}/pdf`,

  // Notes
  getNote: (paperId: string) => request<NoteResponse>(`/api/papers/${paperId}/note`),
  saveNote: (paperId: string, content: string) =>
    request<NoteResponse>(`/api/papers/${paperId}/note`, {
      method: 'PUT',
      body: JSON.stringify({ content }),
    }),

  // Tags
  listTags: () => request<TagWithCount[]>('/api/tags'),
  createTag: (name: string, color: string) =>
    request<Tag>('/api/tags', {
      method: 'POST',
      body: JSON.stringify({ name, color }),
    }),
  updateTag: (id: string, payload: { name?: string; color?: string }) =>
    request<Tag>(`/api/tags/${id}`, {
      method: 'PATCH',
      body: JSON.stringify(payload),
    }),
  deleteTag: (id: string) => request<void>(`/api/tags/${id}`, { method: 'DELETE' }),
  setPaperTags: (paperId: string, tag_ids: string[]) =>
    request<Tag[]>(`/api/papers/${paperId}/tags`, {
      method: 'PUT',
      body: JSON.stringify({ tag_ids }),
    }),

  // Links & Graph
  getPaperLinks: (paperId: string) =>
    request<PaperLinkView[]>(`/api/papers/${paperId}/links`),
  createLink: (payload: {
    source_paper_id: string;
    target_paper_id: string;
    relation_type: string;
    note?: string;
    bidirectional?: boolean;
  }) =>
    request<PaperLinkView>('/api/links', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  updateLink: (
    id: string,
    payload: {
      source_paper_id?: string;
      target_paper_id?: string;
      relation_type?: string;
      note?: string;
      bidirectional?: boolean;
    }
  ) =>
    request<PaperLinkView>(`/api/links/${id}`, {
      method: 'PATCH',
      body: JSON.stringify(payload),
    }),
  deleteLink: (id: string) => request<void>(`/api/links/${id}`, { method: 'DELETE' }),
  getGraph: (params?: { folder_id?: string | null; tag_id?: string | null }) => {
    const search = new URLSearchParams();
    if (params?.folder_id) search.set('folder_id', params.folder_id);
    if (params?.tag_id) search.set('tag_id', params.tag_id);
    const qs = search.toString();
    return request<GraphResponse>(`/api/graph${qs ? `?${qs}` : ''}`);
  },
};
