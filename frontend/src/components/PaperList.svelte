<script lang="ts">
  import {
    BookOpen,
    FileText,
    FolderInput,
    GripVertical,
    Link2,
    NotebookPen,
    Pencil,
    Search,
    Trash2,
    X,
  } from 'lucide-svelte';
  import { api } from '../lib/api';
  import { store } from '../lib/stores.svelte';
  import type { PaperSummary } from '../lib/types';

  let searchTimer: ReturnType<typeof setTimeout> | null = null;
  let movingPaper = $state<PaperSummary | null>(null);
  let moveTargetFolderId = $state<string>('');

  let editingPaper = $state<PaperSummary | null>(null);
  let editTitle = $state('');
  let editAuthors = $state('');
  let editStem = $state('');

  let dropTargetId = $state<string | null>(null);
  let dropPosition = $state<'before' | 'after'>('before');

  let currentFolderLabel = $derived.by(() => {
    if (store.selectedFolderId === null) return '全部论文';
    if (store.selectedFolderId === 'root') return '根目录未归类';
    const found = store.folders.find((f) => f.id === store.selectedFolderId);
    return found ? `/${found.rel_path}` : '未知目录';
  });

  let activeTag = $derived(store.tags.find((t) => t.id === store.selectedTagId) ?? null);

  function handleSearchInput(val: string) {
    store.searchQuery = val;
    if (searchTimer) clearTimeout(searchTimer);
    searchTimer = setTimeout(() => {
      store.refreshPapers();
    }, 220);
  }

  function formatSize(bytes: number): string {
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  }

  async function handleDeletePaper(paper: PaperSummary) {
    if (
      !window.confirm(
        `确定删除 "${paper.title}"？\n将同步删除本地文件 ${paper.pdf_rel_path} 及其笔记。`
      )
    ) {
      return;
    }
    try {
      await api.deletePaper(paper.id);
      if (store.activePaperId === paper.id) {
        store.activePaperId = null;
      }
      await store.refreshAll();
      store.notify('论文已删除', 'success');
    } catch (e) {
      store.notify(e instanceof Error ? e.message : '删除失败', 'error');
    }
  }

  function openMoveDialog(paper: PaperSummary) {
    movingPaper = paper;
    moveTargetFolderId = paper.folder_id ?? '';
  }

  function openEditDialog(paper: PaperSummary) {
    editingPaper = paper;
    editTitle = paper.title;
    editAuthors = paper.authors;
    editStem = paper.file_stem;
  }

  async function confirmEdit(e: SubmitEvent) {
    e.preventDefault();
    if (!editingPaper) return;
    const cleanedTitle = editTitle.trim();
    const cleanedStem = editStem.trim().replace(/\.pdf$/i, '');
    if (!cleanedTitle) return;

    try {
      await api.updatePaper(editingPaper.id, {
        title: cleanedTitle,
        authors: editAuthors.trim(),
        file_stem: cleanedStem && cleanedStem !== editingPaper.file_stem ? cleanedStem : undefined,
      });
      editingPaper = null;
      await store.refreshAll();
      store.notify('已更新论文信息与文件名', 'success');
    } catch (err) {
      store.notify(err instanceof Error ? err.message : '更新失败', 'error');
    }
  }

  function handleDragStart(e: DragEvent, paper: PaperSummary) {
    store.draggingPaperId = paper.id;
    if (e.dataTransfer) {
      e.dataTransfer.effectAllowed = 'move';
      e.dataTransfer.setData('application/x-offprint-paper-id', paper.id);
      e.dataTransfer.setData('text/plain', paper.id);
    }
  }

  function handleDragEnd() {
    store.draggingPaperId = null;
    dropTargetId = null;
  }

  function handleRowDragOver(e: DragEvent, targetPaper: PaperSummary) {
    if (!store.draggingPaperId || store.draggingPaperId === targetPaper.id) {
      return;
    }
    e.preventDefault();
    if (e.dataTransfer) {
      e.dataTransfer.dropEffect = 'move';
    }
    const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const isAfter = e.clientY > rect.top + rect.height / 2;
    dropTargetId = targetPaper.id;
    dropPosition = isAfter ? 'after' : 'before';
  }

  function handleRowDragLeave(targetPaper: PaperSummary) {
    if (dropTargetId === targetPaper.id) {
      dropTargetId = null;
    }
  }

  async function handleRowDrop(e: DragEvent, targetPaper: PaperSummary) {
    e.preventDefault();
    e.stopPropagation();
    const draggedId =
      store.draggingPaperId ||
      e.dataTransfer?.getData('application/x-offprint-paper-id') ||
      e.dataTransfer?.getData('text/plain');
    const position = dropPosition;
    dropTargetId = null;
    store.draggingPaperId = null;

    if (!draggedId || draggedId === targetPaper.id) return;

    const list = [...store.papers];
    const fromIdx = list.findIndex((p) => p.id === draggedId);
    const targetIdx = list.findIndex((p) => p.id === targetPaper.id);
    if (fromIdx === -1 || targetIdx === -1) return;

    const [moved] = list.splice(fromIdx, 1);
    let insertIdx = list.findIndex((p) => p.id === targetPaper.id);
    if (position === 'after') {
      insertIdx += 1;
    }
    list.splice(insertIdx, 0, moved);

    // Optimistic update for instant visual feedback
    store.papers = list;

    try {
      await api.reorderPapers(list.map((p) => p.id));
      await store.refreshMeta();
    } catch (err) {
      store.notify(err instanceof Error ? err.message : '保存排序失败', 'error');
      await store.refreshPapers();
    }
  }

  async function confirmMove() {
    if (!movingPaper) return;
    try {
      await api.updatePaper(movingPaper.id, {
        folder_id: moveTargetFolderId || null,
      });
      movingPaper = null;
      await store.refreshAll();
      store.notify('论文及笔记已移动到目标目录', 'success');
    } catch (e) {
      store.notify(e instanceof Error ? e.message : '移动失败', 'error');
    }
  }
</script>

<div class="flex-1 flex flex-col h-full overflow-hidden bg-slate-50/70">
  <!-- Filter bar -->
  <div class="px-6 py-3 bg-white border-b border-slate-200 flex items-center justify-between gap-4">
    <div class="flex items-center gap-2 min-w-0">
      <h2 class="text-sm font-semibold text-slate-800 truncate">{currentFolderLabel}</h2>
      {#if activeTag}
        <span
          class="inline-flex items-center gap-1 rounded-full px-2.5 py-0.5 text-xs font-medium text-white"
          style="background-color: {activeTag.color}"
        >
          {activeTag.name}
          <button
            type="button"
            class="hover:opacity-80 cursor-pointer"
            onclick={() => {
              store.selectedTagId = null;
              store.refreshPapers();
            }}
          >
            <X class="w-3 h-3" />
          </button>
        </span>
      {/if}
      <span class="text-xs text-slate-400">({store.papers.length} 篇)</span>
      {#if store.selectedFolderId !== null && store.selectedFolderId !== 'root'}
        <button
          type="button"
          class="ml-1 rounded-md border px-2 py-0.5 text-[11px] transition-colors cursor-pointer {store.recursiveFolder
            ? 'border-indigo-200 bg-indigo-50 text-indigo-700'
            : 'border-slate-200 bg-white text-slate-500 hover:bg-slate-50'}"
          onclick={() => {
            store.recursiveFolder = !store.recursiveFolder;
            store.refreshPapers();
          }}
          title="切换是否包含子目录中的论文"
        >
          {store.recursiveFolder ? '含子目录' : '仅当前目录'}
        </button>
      {/if}
    </div>

    <div class="relative w-72">
      <Search class="w-4 h-4 text-slate-400 absolute left-3 top-1/2 -translate-y-1/2" />
      <input
        type="text"
        value={store.searchQuery}
        oninput={(e) => handleSearchInput((e.currentTarget as HTMLInputElement).value)}
        placeholder="搜索标题、作者或文件名..."
        class="w-full rounded-lg border border-slate-200 bg-slate-50 pl-9 pr-3 py-1.5 text-sm focus:bg-white focus:border-indigo-500 focus:outline-none"
      />
    </div>
  </div>

  <!-- Papers list -->
  <div class="flex-1 overflow-y-auto px-6 py-5">
    {#if store.loadingPapers}
      <div class="text-center py-16 text-sm text-slate-400">加载中...</div>
    {:else if store.papers.length === 0}
      <div class="text-center py-20 space-y-2">
        <FileText class="w-10 h-10 text-slate-300 mx-auto" />
        <p class="text-sm text-slate-500">当前筛选条件下暂无论文</p>
        <p class="text-xs text-slate-400">点击左侧「导入论文 PDF」下载或上传，或将 PDF 放入本地 library 目录后点击同步</p>
      </div>
    {:else}
      <div class="max-w-4xl mx-auto divide-y divide-slate-100 rounded-xl border border-slate-200/90 bg-white shadow-2xs overflow-hidden">
        {#each store.papers as paper (paper.id)}
          <div
            draggable="true"
            ondragstart={(e) => handleDragStart(e, paper)}
            ondragend={handleDragEnd}
            ondragover={(e) => handleRowDragOver(e, paper)}
            ondragleave={() => handleRowDragLeave(paper)}
            ondrop={(e) => handleRowDrop(e, paper)}
            class="group relative px-4 py-3.5 hover:bg-slate-50/90 transition-colors cursor-pointer flex items-center gap-3 {store.draggingPaperId === paper.id ? 'opacity-45 bg-indigo-50/40' : ''} {dropTargetId === paper.id && dropPosition === 'before' ? 'border-t-2 border-t-indigo-500' : ''} {dropTargetId === paper.id && dropPosition === 'after' ? 'border-b-2 border-b-indigo-500' : ''}"
            role="button"
            tabindex="0"
            onclick={() => store.openReader(paper.id)}
            onkeydown={(e) => e.key === 'Enter' && store.openReader(paper.id)}
          >
            <!-- Drag handle -->
            <div
              class="text-slate-300 group-hover:text-slate-400 cursor-grab active:cursor-grabbing shrink-0 -ml-1"
              title="拖拽调整顺序，或拖到左侧目录移动"
            >
              <GripVertical class="w-4 h-4" />
            </div>

            <!-- Left icon -->
            <div class="h-10 w-8 shrink-0 rounded-md bg-indigo-50 border border-indigo-100/80 flex items-center justify-center text-indigo-600">
              <FileText class="w-4 h-4" />
            </div>

            <!-- Main info -->
            <div class="min-w-0 flex-1 space-y-1">
              <div class="flex items-center gap-2">
                <h3 class="text-[15px] font-semibold text-slate-900 group-hover:text-indigo-700 truncate">
                  {paper.title}
                </h3>
                {#if paper.year}
                  <span class="shrink-0 rounded-md bg-slate-100 px-1.5 py-0.5 text-[11px] font-medium text-slate-600">
                    {paper.year}
                  </span>
                {/if}
                {#each paper.tags as tag (tag.id)}
                  <span
                    class="shrink-0 inline-flex items-center rounded-full px-2 py-0.5 text-[11px] font-medium text-white"
                    style="background-color: {tag.color}"
                  >
                    {tag.name}
                  </span>
                {/each}
              </div>

              <div class="flex flex-wrap items-center gap-x-2.5 gap-y-0.5 text-xs text-slate-500">
                {#if paper.authors}
                  <span class="truncate max-w-xs text-slate-600">{paper.authors}</span>
                  <span class="text-slate-300">·</span>
                {/if}
                <span class="text-slate-400 truncate max-w-sm" title={paper.pdf_rel_path}>
                  {paper.pdf_rel_path}
                </span>
                <span class="text-slate-300">·</span>
                <span class="text-slate-400">{formatSize(paper.file_size)}</span>
                {#if paper.page_count}
                  <span class="text-slate-300">·</span>
                  <span class="text-slate-400">p.{paper.last_read_page}/{paper.page_count}</span>
                {/if}
                {#if paper.has_note}
                  <span class="inline-flex items-center gap-1 text-emerald-600 font-medium">
                    <NotebookPen class="w-3 h-3" />
                    笔记
                  </span>
                {/if}
                {#if paper.link_count > 0}
                  <span class="inline-flex items-center gap-1 text-indigo-600">
                    <Link2 class="w-3 h-3" />
                    {paper.link_count}
                  </span>
                {/if}
              </div>
            </div>

            <!-- Right actions -->
            <div class="flex items-center gap-1 shrink-0 opacity-70 group-hover:opacity-100 transition-opacity">
              <button
                type="button"
                class="inline-flex items-center gap-1 rounded-lg bg-indigo-50 px-2.5 py-1.5 text-xs font-medium text-indigo-700 hover:bg-indigo-100 cursor-pointer"
                onclick={(e) => {
                  e.stopPropagation();
                  store.openReader(paper.id);
                }}
              >
                <BookOpen class="w-3.5 h-3.5" />
                阅读
              </button>
              <button
                type="button"
                class="p-1.5 rounded-lg text-slate-400 hover:bg-slate-200/70 hover:text-slate-700 cursor-pointer"
                title="编辑标题与重命名 PDF"
                onclick={(e) => {
                  e.stopPropagation();
                  openEditDialog(paper);
                }}
              >
                <Pencil class="w-4 h-4" />
              </button>
              <button
                type="button"
                class="p-1.5 rounded-lg text-slate-400 hover:bg-slate-200/70 hover:text-slate-700 cursor-pointer"
                title="移动到其他目录"
                onclick={(e) => {
                  e.stopPropagation();
                  openMoveDialog(paper);
                }}
              >
                <FolderInput class="w-4 h-4" />
              </button>
              <span class="mx-1.5 h-4 w-px bg-slate-200" aria-hidden="true"></span>
              <button
                type="button"
                class="p-1.5 rounded-lg text-slate-400 hover:bg-red-50 hover:text-red-600 cursor-pointer"
                title="删除论文"
                onclick={(e) => {
                  e.stopPropagation();
                  handleDeletePaper(paper);
                }}
              >
                <Trash2 class="w-4 h-4" />
              </button>
            </div>
          </div>
        {/each}
      </div>
    {/if}
  </div>
</div>

{#if editingPaper}
  <div class="fixed inset-0 z-50 flex items-center justify-center bg-slate-900/40 p-4">
    <form
      onsubmit={confirmEdit}
      class="w-full max-w-md rounded-xl bg-white p-5 shadow-xl border border-slate-200 space-y-4"
    >
      <h3 class="text-sm font-semibold text-slate-800">编辑论文标题与 PDF 文件名</h3>

      <div class="space-y-3">
        <div>
          <div class="flex items-center justify-between mb-1">
            <label class="text-xs font-medium text-slate-600" for="edit-title">显示标题</label>
            <button
              type="button"
              class="text-[11px] text-indigo-600 hover:underline cursor-pointer"
              onclick={() => (editTitle = editStem)}
            >
              使用文件名作为标题
            </button>
          </div>
          <input
            id="edit-title"
            type="text"
            bind:value={editTitle}
            required
            class="w-full rounded-lg border border-slate-300 px-3 py-2 text-sm focus:border-indigo-500 focus:outline-none"
          />
        </div>

        <div>
          <label class="block text-xs font-medium text-slate-600 mb-1" for="edit-authors">
            作者（留空则不显示）
          </label>
          <input
            id="edit-authors"
            type="text"
            bind:value={editAuthors}
            placeholder="可选"
            class="w-full rounded-lg border border-slate-300 px-3 py-2 text-sm focus:border-indigo-500 focus:outline-none"
          />
        </div>

        <div>
          <div class="flex items-center justify-between mb-1">
            <label class="text-xs font-medium text-slate-600" for="edit-stem">
              PDF 文件名（同步改名同目录笔记）
            </label>
            <button
              type="button"
              class="text-[11px] text-indigo-600 hover:underline cursor-pointer"
              onclick={() => (editStem = editTitle)}
            >
              同步为标题
            </button>
          </div>
          <div class="flex items-center rounded-lg border border-slate-300 focus-within:border-indigo-500 overflow-hidden">
            <input
              id="edit-stem"
              type="text"
              bind:value={editStem}
              required
              class="flex-1 px-3 py-2 text-sm focus:outline-none"
            />
            <span class="px-2.5 py-2 text-xs text-slate-400 bg-slate-50 border-l border-slate-200">.pdf</span>
          </div>
        </div>
      </div>

      <div class="flex justify-end gap-2 pt-1">
        <button
          type="button"
          class="rounded-lg border border-slate-200 px-3 py-1.5 text-xs text-slate-600 hover:bg-slate-50 cursor-pointer"
          onclick={() => (editingPaper = null)}
        >
          取消
        </button>
        <button
          type="submit"
          class="rounded-lg bg-indigo-600 px-3.5 py-1.5 text-xs font-medium text-white hover:bg-indigo-700 cursor-pointer"
        >
          保存修改
        </button>
      </div>
    </form>
  </div>
{/if}

{#if movingPaper}
  <div class="fixed inset-0 z-50 flex items-center justify-center bg-slate-900/40 p-4">
    <div class="w-full max-w-sm rounded-xl bg-white p-5 shadow-xl border border-slate-200 space-y-4">
      <h3 class="text-sm font-semibold text-slate-800">移动论文到目录</h3>
      <p class="text-xs text-slate-500 truncate">{movingPaper.title}</p>
      <select
        bind:value={moveTargetFolderId}
        class="w-full rounded-lg border border-slate-300 bg-white px-3 py-2 text-sm focus:border-indigo-500 focus:outline-none"
      >
        <option value="">/ (库根目录)</option>
        {#each store.folders as f (f.id)}
          <option value={f.id}>/{f.rel_path}</option>
        {/each}
      </select>
      <div class="flex justify-end gap-2">
        <button
          type="button"
          class="rounded-lg border border-slate-200 px-3 py-1.5 text-xs text-slate-600 hover:bg-slate-50 cursor-pointer"
          onclick={() => (movingPaper = null)}
        >
          取消
        </button>
        <button
          type="submit"
          class="rounded-lg bg-indigo-600 px-3 py-1.5 text-xs font-medium text-white hover:bg-indigo-700 cursor-pointer"
          onclick={confirmMove}
        >
          确认移动
        </button>
      </div>
    </div>
  </div>
{/if}
