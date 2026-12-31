<script lang="ts">
  import {
    FolderPlus,
    HardDrive,
    Library,
    Pencil,
    Plus,
    RefreshCw,
    X,
  } from 'lucide-svelte';
  import { api } from '../lib/api';
  import { store } from '../lib/stores.svelte';
  import { TAG_COLORS, type FolderNode } from '../lib/types';
  import FolderTreeItem from './FolderTreeItem.svelte';

  interface Props {
    onOpenImport: () => void;
  }

  let { onOpenImport }: Props = $props();

  let syncing = $state(false);
  let addingTag = $state(false);
  let newTagName = $state('');
  let newTagColor = $state(TAG_COLORS[0]);
  let editingTagId = $state<string | null>(null);
  let editTagName = $state('');
  let editTagColor = $state(TAG_COLORS[0]);
  let rootDragOver = $state(false);
  let folderHeaderDragOver = $state(false);

  async function handleDropFolder(draggedFolderId: string, targetParentId: string | null) {
    const dragged = store.folders.find((f) => f.id === draggedFolderId);
    if (!dragged || dragged.parent_id === targetParentId) return;
    try {
      await api.updateFolder(draggedFolderId, { parent_id: targetParentId });
      await store.refreshAll();
      const targetLabel = targetParentId
        ? `/${store.folders.find((f) => f.id === targetParentId)?.rel_path ?? ''}`
        : '顶级目录';
      store.notify(`已移动目录 "${dragged.name}" 到 ${targetLabel}`, 'success');
    } catch (err) {
      store.notify(err instanceof Error ? err.message : '移动目录失败', 'error');
    }
  }

  async function handleDropPaper(paperId: string, targetFolderId: string | null) {
    store.draggingPaperId = null;
    const existing = store.allPapers.find((p) => p.id === paperId);
    if (existing && existing.folder_id === targetFolderId) {
      return;
    }
    try {
      await api.updatePaper(paperId, { folder_id: targetFolderId });
      await store.refreshAll();
      const targetName = targetFolderId
        ? `/${store.folders.find((f) => f.id === targetFolderId)?.rel_path ?? ''}`
        : '/ (根目录)';
      store.notify(`已移动到 ${targetName}`, 'success');
    } catch (err) {
      store.notify(err instanceof Error ? err.message : '移动论文失败', 'error');
    }
  }

  function selectFolder(id: string | null) {
    store.selectedFolderId = id;
    store.view = 'library';
    store.refreshPapers();
  }

  function selectTag(id: string | null) {
    store.selectedTagId = store.selectedTagId === id ? null : id;
    store.view = 'library';
    store.refreshPapers();
  }

  async function handleCreateFolder(parentId: string | null) {
    const name = window.prompt(parentId ? '输入子目录名称：' : '输入新目录名称：');
    if (!name?.trim()) return;
    try {
      await api.createFolder(name.trim(), parentId);
      await store.refreshMeta();
      store.notify(`已创建目录 "${name.trim()}"`, 'success');
    } catch (e) {
      store.notify(e instanceof Error ? e.message : '创建目录失败', 'error');
    }
  }

  async function handleRenameFolder(node: FolderNode) {
    const name = window.prompt('输入新目录名称：', node.name);
    if (!name?.trim() || name.trim() === node.name) return;
    try {
      await api.updateFolder(node.id, { name: name.trim() });
      await store.refreshAll();
      store.notify('目录已重命名并同步磁盘路径', 'success');
    } catch (e) {
      store.notify(e instanceof Error ? e.message : '重命名失败', 'error');
    }
  }

  async function handleDeleteFolder(node: FolderNode) {
    try {
      await api.deleteFolder(node.id, false);
      if (store.selectedFolderId === node.id) {
        store.selectedFolderId = null;
      }
      await store.refreshAll();
      store.notify(`已删除目录 "${node.name}"`, 'success');
    } catch (e) {
      const msg = e instanceof Error ? e.message : '删除失败';
      if (msg.includes('force=true')) {
        const confirmed = window.confirm(
          `目录 "${node.rel_path}" 非空。是否连同其中的子目录、PDF 和笔记一并从磁盘删除？`
        );
        if (!confirmed) return;
        try {
          await api.deleteFolder(node.id, true);
          if (store.selectedFolderId === node.id) {
            store.selectedFolderId = null;
          }
          await store.refreshAll();
          store.notify(`已递归删除目录 "${node.name}"`, 'success');
        } catch (err) {
          store.notify(err instanceof Error ? err.message : '删除失败', 'error');
        }
      } else {
        store.notify(msg, 'error');
      }
    }
  }

  async function handleCreateTag(e: SubmitEvent) {
    e.preventDefault();
    if (!newTagName.trim()) return;
    try {
      await api.createTag(newTagName.trim(), newTagColor);
      newTagName = '';
      addingTag = false;
      await store.refreshMeta();
      store.notify('标签已创建', 'success');
    } catch (err) {
      store.notify(err instanceof Error ? err.message : '创建标签失败', 'error');
    }
  }

  function startEditTag(id: string, name: string, color: string) {
    editingTagId = id;
    editTagName = name;
    editTagColor = color;
  }

  async function handleUpdateTag(e: SubmitEvent) {
    e.preventDefault();
    if (!editingTagId || !editTagName.trim()) return;
    try {
      await api.updateTag(editingTagId, {
        name: editTagName.trim(),
        color: editTagColor,
      });
      editingTagId = null;
      await store.refreshAll();
      store.notify('标签已更新', 'success');
    } catch (err) {
      store.notify(err instanceof Error ? err.message : '更新标签失败', 'error');
    }
  }

  async function handleDeleteTag(id: string, name: string) {
    if (!window.confirm(`确定删除标签 "${name}"？`)) return;
    try {
      await api.deleteTag(id);
      if (store.selectedTagId === id) {
        store.selectedTagId = null;
      }
      await store.refreshAll();
      store.notify(`已删除标签 "${name}"`, 'success');
    } catch (err) {
      store.notify(err instanceof Error ? err.message : '删除标签失败', 'error');
    }
  }

  async function handleSyncVault() {
    syncing = true;
    try {
      const report = await api.syncVault();
      await store.refreshAll();
      store.notify(
        `同步完成：新增目录 ${report.folders_added}，新增论文 ${report.papers_added}，清理 ${report.papers_removed}`,
        'success'
      );
    } catch (err) {
      store.notify(err instanceof Error ? err.message : '同步失败', 'error');
    } finally {
      syncing = false;
    }
  }
</script>

<aside class="w-64 shrink-0 border-r border-slate-200 bg-white flex flex-col h-full">
  <div class="p-3 border-b border-slate-100 flex flex-col gap-2">
    <button
      type="button"
      class="w-full flex items-center justify-center gap-2 rounded-lg bg-indigo-600 px-3 py-2 text-sm font-medium text-white shadow-xs hover:bg-indigo-700 transition-colors cursor-pointer"
      onclick={onOpenImport}
    >
      <Plus class="w-4 h-4" />
      <span>导入论文 PDF</span>
    </button>
    <button
      type="button"
      class="w-full flex items-center justify-center gap-1.5 rounded-lg border border-slate-200 bg-slate-50 px-3 py-1.5 text-xs font-medium text-slate-600 hover:bg-slate-100 transition-colors cursor-pointer disabled:opacity-50"
      onclick={handleSyncVault}
      disabled={syncing}
      title="扫描本地目录树并同步到 SQLite"
    >
      <RefreshCw class="w-3.5 h-3.5 {syncing ? 'animate-spin' : ''}" />
      <span>{syncing ? '正在同步...' : '同步本地 Vault'}</span>
    </button>
  </div>

  <div class="flex-1 overflow-y-auto px-2 py-3 space-y-5">
    <!-- Built-in scopes -->
    <div class="space-y-0.5">
      <button
        type="button"
        class="w-full flex items-center gap-2 rounded-md px-2.5 py-1.5 text-sm transition-colors cursor-pointer {store.selectedFolderId === null
          ? 'bg-indigo-50 text-indigo-700 font-medium'
          : 'text-slate-700 hover:bg-slate-100'}"
        onclick={() => selectFolder(null)}
      >
        <Library class="w-4 h-4 shrink-0" />
        <span class="flex-1 text-left">全部论文</span>
        <span class="text-xs text-slate-400">{store.allPapers.length}</span>
      </button>

      <button
        type="button"
        class="w-full flex items-center gap-2 rounded-md px-2.5 py-1.5 text-sm transition-colors cursor-pointer {rootDragOver
          ? 'bg-indigo-100 text-indigo-800 ring-2 ring-indigo-400 font-medium'
          : store.selectedFolderId === 'root'
            ? 'bg-indigo-50 text-indigo-700 font-medium'
            : 'text-slate-700 hover:bg-slate-100'}"
        ondragover={(e) => {
          e.preventDefault();
          if (e.dataTransfer) e.dataTransfer.dropEffect = 'move';
          rootDragOver = true;
        }}
        ondragleave={() => (rootDragOver = false)}
        ondrop={(e) => {
          e.preventDefault();
          rootDragOver = false;
          const draggedFolderId = e.dataTransfer?.getData('application/x-offprint-folder-id');
          if (draggedFolderId) {
            handleDropFolder(draggedFolderId, null);
            return;
          }
          const paperId =
            e.dataTransfer?.getData('application/x-offprint-paper-id') ||
            e.dataTransfer?.getData('text/plain');
          if (paperId) handleDropPaper(paperId, null);
        }}
        onclick={() => selectFolder('root')}
      >
        <HardDrive class="w-4 h-4 shrink-0" />
        <span class="flex-1 text-left">根目录未归类</span>
      </button>
    </div>

    <!-- Folders -->
    <div>
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div
        class="flex items-center justify-between px-2 py-0.5 mb-1.5 rounded transition-colors {folderHeaderDragOver
          ? 'bg-indigo-100 ring-2 ring-indigo-400'
          : ''}"
        ondragover={(e) => {
          e.preventDefault();
          if (e.dataTransfer) e.dataTransfer.dropEffect = 'move';
          folderHeaderDragOver = true;
        }}
        ondragleave={() => (folderHeaderDragOver = false)}
        ondrop={(e) => {
          e.preventDefault();
          folderHeaderDragOver = false;
          const draggedFolderId = e.dataTransfer?.getData('application/x-offprint-folder-id');
          if (draggedFolderId) handleDropFolder(draggedFolderId, null);
        }}
        title="拖放子目录到此可移回顶级目录"
      >
        <span class="text-xs font-semibold uppercase tracking-wider text-slate-400">目录</span>
        <button
          type="button"
          class="p-1 rounded hover:bg-slate-100 text-slate-400 hover:text-slate-700 cursor-pointer"
          title="新建顶级目录"
          onclick={() => handleCreateFolder(null)}
        >
          <FolderPlus class="w-3.5 h-3.5" />
        </button>
      </div>

      {#if store.folderTree.length === 0}
        <p class="px-2.5 py-1 text-xs text-slate-400">暂无目录，点击右上角创建</p>
      {:else}
        <div class="space-y-0.5">
          {#each store.folderTree as node (node.id)}
            <FolderTreeItem
              {node}
              selectedFolderId={store.selectedFolderId}
              onSelect={(id) => selectFolder(id)}
              onCreateChild={(pid) => handleCreateFolder(pid)}
              onRename={handleRenameFolder}
              onDelete={handleDeleteFolder}
              onDropPaper={(pid, fid) => handleDropPaper(pid, fid)}
              onDropFolder={(src, dst) => handleDropFolder(src, dst)}
            />
          {/each}
        </div>
      {/if}
    </div>

    <!-- Tags -->
    <div>
      <div class="flex items-center justify-between px-2 mb-1.5">
        <span class="text-xs font-semibold uppercase tracking-wider text-slate-400">标签</span>
        <button
          type="button"
          class="p-1 rounded hover:bg-slate-100 text-slate-400 hover:text-slate-700 cursor-pointer"
          title="新建标签"
          onclick={() => (addingTag = !addingTag)}
        >
          <Plus class="w-3.5 h-3.5" />
        </button>
      </div>

      {#if addingTag}
        <form onsubmit={handleCreateTag} class="mx-2 mb-2 p-2 rounded-lg bg-slate-50 border border-slate-200 space-y-2">
          <input
            type="text"
            bind:value={newTagName}
            placeholder="标签名..."
            class="w-full rounded border border-slate-300 bg-white px-2 py-1 text-xs focus:outline-none focus:border-indigo-500"
          />
          <div class="flex items-center justify-between">
            <div class="flex items-center gap-1">
              {#each TAG_COLORS as c}
                <button
                  type="button"
                  class="w-4 h-4 rounded-full cursor-pointer {newTagColor === c ? 'ring-2 ring-offset-1 ring-slate-600' : ''}"
                  style="background-color: {c}"
                  onclick={() => (newTagColor = c)}
                  aria-label={c}
                ></button>
              {/each}
            </div>
            <button
              type="submit"
              class="rounded bg-indigo-600 px-2 py-0.5 text-xs text-white hover:bg-indigo-700 cursor-pointer"
            >
              添加
            </button>
          </div>
        </form>
      {/if}

      {#if store.tags.length === 0}
        <p class="px-2.5 py-1 text-xs text-slate-400">暂无标签</p>
      {:else}
        <div class="space-y-0.5">
          {#each store.tags as tag (tag.id)}
            {#if editingTagId === tag.id}
              <form
                onsubmit={handleUpdateTag}
                class="mx-2 my-1 p-2 rounded-lg bg-slate-50 border border-indigo-200 space-y-2"
              >
                <input
                  type="text"
                  bind:value={editTagName}
                  required
                  class="w-full rounded border border-slate-300 bg-white px-2 py-1 text-xs focus:outline-none focus:border-indigo-500"
                />
                <div class="flex items-center justify-between">
                  <div class="flex items-center gap-1">
                    {#each TAG_COLORS as c}
                      <button
                        type="button"
                        class="w-4 h-4 rounded-full cursor-pointer {editTagColor === c ? 'ring-2 ring-offset-1 ring-slate-600' : ''}"
                        style="background-color: {c}"
                        onclick={() => (editTagColor = c)}
                        aria-label={c}
                      ></button>
                    {/each}
                  </div>
                  <div class="flex items-center gap-1">
                    <button
                      type="button"
                      class="rounded px-1.5 py-0.5 text-xs text-slate-500 hover:bg-slate-200 cursor-pointer"
                      onclick={() => (editingTagId = null)}
                    >
                      取消
                    </button>
                    <button
                      type="submit"
                      class="rounded bg-indigo-600 px-2 py-0.5 text-xs text-white hover:bg-indigo-700 cursor-pointer"
                    >
                      保存
                    </button>
                  </div>
                </div>
              </form>
            {:else}
              <div
                class="group flex items-center gap-2 rounded-md px-2.5 py-1.5 text-sm cursor-pointer transition-colors {store.selectedTagId === tag.id
                  ? 'bg-indigo-50 text-indigo-700 font-medium'
                  : 'text-slate-700 hover:bg-slate-100'}"
                role="button"
                tabindex="0"
                onclick={() => selectTag(tag.id)}
                onkeydown={(e) => e.key === 'Enter' && selectTag(tag.id)}
              >
                <span
                  class="w-2.5 h-2.5 rounded-full shrink-0"
                  style="background-color: {tag.color}"
                ></span>
                <span class="truncate flex-1">{tag.name}</span>
                <span class="text-xs text-slate-400 group-hover:hidden">{tag.paper_count}</span>
                <div class="hidden group-hover:flex items-center gap-1 shrink-0">
                  <button
                    type="button"
                    class="p-1 rounded hover:bg-slate-200 text-slate-400 hover:text-slate-700"
                    title="编辑标签"
                    onclick={(e) => {
                      e.stopPropagation();
                      startEditTag(tag.id, tag.name, tag.color);
                    }}
                  >
                    <Pencil class="w-3 h-3" />
                  </button>
                  <span class="mx-0.5 h-3 w-px bg-slate-200" aria-hidden="true"></span>
                  <button
                    type="button"
                    class="p-1 rounded hover:bg-red-100 text-slate-400 hover:text-red-600"
                    title="删除标签"
                    onclick={(e) => {
                      e.stopPropagation();
                      handleDeleteTag(tag.id, tag.name);
                    }}
                  >
                    <X class="w-3.5 h-3.5" />
                  </button>
                </div>
              </div>
            {/if}
          {/each}
        </div>
      {/if}
    </div>
  </div>
</aside>
