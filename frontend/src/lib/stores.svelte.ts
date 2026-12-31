import { api } from './api';
import type { ActiveView, Folder, FolderNode, PaperSummary, TagWithCount } from './types';

export function buildFolderTree(folders: Folder[]): FolderNode[] {
  const map = new Map<string, FolderNode>();
  const roots: FolderNode[] = [];

  for (const f of folders) {
    map.set(f.id, { ...f, children: [] });
  }
  for (const f of folders) {
    const node = map.get(f.id)!;
    if (f.parent_id && map.has(f.parent_id)) {
      map.get(f.parent_id)!.children.push(node);
    } else {
      roots.push(node);
    }
  }
  return roots;
}

class AppStore {
  view = $state<ActiveView>('library');
  folders = $state<Folder[]>([]);
  tags = $state<TagWithCount[]>([]);
  papers = $state<PaperSummary[]>([]);
  allPapers = $state<PaperSummary[]>([]);

  selectedFolderId = $state<string | null>(null); // null = all papers, 'root' = root only, uuid = folder
  recursiveFolder = $state<boolean>(true);
  selectedTagId = $state<string | null>(null);
  searchQuery = $state<string>('');
  activePaperId = $state<string | null>(null);
  draggingPaperId = $state<string | null>(null);

  loadingPapers = $state<boolean>(false);
  toast = $state<{ message: string; type: 'info' | 'error' | 'success' } | null>(null);

  folderTree = $derived(buildFolderTree(this.folders));

  private toastTimer: ReturnType<typeof setTimeout> | null = null;

  notify(message: string, type: 'info' | 'error' | 'success' = 'info') {
    this.toast = { message, type };
    if (this.toastTimer) clearTimeout(this.toastTimer);
    this.toastTimer = setTimeout(() => {
      this.toast = null;
    }, 3200);
  }

  async refreshMeta() {
    const [folders, tags, allPapers] = await Promise.all([
      api.listFolders(),
      api.listTags(),
      api.listPapers(),
    ]);
    this.folders = folders;
    this.tags = tags;
    this.allPapers = allPapers;
  }

  async refreshPapers() {
    this.loadingPapers = true;
    try {
      this.papers = await api.listPapers({
        folder_id: this.selectedFolderId,
        recursive: this.recursiveFolder,
        tag_id: this.selectedTagId,
        q: this.searchQuery,
      });
    } catch (e) {
      this.notify(e instanceof Error ? e.message : '加载论文失败', 'error');
    } finally {
      this.loadingPapers = false;
    }
  }

  async refreshAll() {
    await Promise.all([this.refreshMeta(), this.refreshPapers()]);
  }

  openReader(paperId: string) {
    this.activePaperId = paperId;
    this.view = 'reader';
  }
}

export const store = new AppStore();
