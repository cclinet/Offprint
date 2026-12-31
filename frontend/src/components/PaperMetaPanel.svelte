<script lang="ts">
  import {
    ArrowDownLeft,
    ArrowLeftRight,
    ArrowUpRight,
    Link2,
    Pencil,
    Plus,
    Save,
    Trash2,
  } from 'lucide-svelte';
  import { api } from '../lib/api';
  import { store } from '../lib/stores.svelte';
  import { RELATION_TYPES, type PaperDetail } from '../lib/types';

  interface Props {
    paper: PaperDetail;
    onUpdated: (updated: PaperDetail) => void;
    onOpenPaper: (id: string) => void;
  }

  let { paper, onUpdated, onOpenPaper }: Props = $props();

  let title = $state('');
  let authors = $state('');
  let year = $state<number | null>(null);
  let folderId = $state('');
  let fileStem = $state('');
  let savingMeta = $state(false);

  // Add link form
  let targetPaperId = $state('');
  let addDirection = $state<'outgoing' | 'incoming' | 'bidirectional'>('outgoing');
  let relationType = $state('cites');
  let linkNote = $state('');
  let addingLink = $state(false);

  // Edit link inline state
  let editingLinkId = $state<string | null>(null);
  let editSourceId = $state('');
  let editTargetId = $state('');
  let editBidirectional = $state(false);
  let editLinkType = $state('');
  let editLinkNote = $state('');
  let updatingLink = $state(false);

  $effect(() => {
    title = paper.title;
    authors = paper.authors;
    year = paper.year ?? null;
    folderId = paper.folder_id ?? '';
    fileStem = paper.file_stem;
  });

  let otherPapers = $derived(store.allPapers.filter((p) => p.id !== paper.id));

  async function saveMetadata(e: SubmitEvent) {
    e.preventDefault();
    savingMeta = true;
    try {
      const validYear = typeof year === 'number' && Number.isFinite(year) ? Math.trunc(year) : null;
      const cleanedStem = fileStem.trim().replace(/\.pdf$/i, '');
      const updated = await api.updatePaper(paper.id, {
        title: title.trim() || paper.title,
        authors: authors.trim(),
        year: validYear,
        folder_id: folderId || null,
        file_stem: cleanedStem && cleanedStem !== paper.file_stem ? cleanedStem : undefined,
      });
      onUpdated(updated);
      await store.refreshAll();
      store.notify('元信息已更新', 'success');
    } catch (err) {
      store.notify(err instanceof Error ? err.message : '更新失败', 'error');
    } finally {
      savingMeta = false;
    }
  }

  async function toggleTag(tagId: string) {
    const currentIds = paper.tags.map((t) => t.id);
    const nextIds = currentIds.includes(tagId)
      ? currentIds.filter((id) => id !== tagId)
      : [...currentIds, tagId];
    try {
      const tags = await api.setPaperTags(paper.id, nextIds);
      onUpdated({ ...paper, tags });
      await store.refreshAll();
    } catch (err) {
      store.notify(err instanceof Error ? err.message : '更新标签失败', 'error');
    }
  }

  async function handleAddLink(e: SubmitEvent) {
    e.preventDefault();
    if (!targetPaperId) return;
    addingLink = true;
    try {
      const source_paper_id = addDirection === 'incoming' ? targetPaperId : paper.id;
      const target_paper_id = addDirection === 'incoming' ? paper.id : targetPaperId;
      await api.createLink({
        source_paper_id,
        target_paper_id,
        relation_type: relationType.trim() || 'related',
        note: linkNote.trim(),
        bidirectional: addDirection === 'bidirectional',
      });
      targetPaperId = '';
      linkNote = '';
      const refreshed = await api.getPaper(paper.id);
      onUpdated(refreshed);
      await store.refreshAll();
      store.notify('已建立论文关联', 'success');
    } catch (err) {
      store.notify(err instanceof Error ? err.message : '创建关联失败', 'error');
    } finally {
      addingLink = false;
    }
  }

  function startEditLink(
    id: string,
    sourceId: string,
    targetId: string,
    type: string,
    note: string,
    bidirectional: boolean
  ) {
    editingLinkId = id;
    editSourceId = sourceId;
    editTargetId = targetId;
    editBidirectional = bidirectional;
    editLinkType = type;
    editLinkNote = note;
  }

  function swapEditDirection() {
    const tmp = editSourceId;
    editSourceId = editTargetId;
    editTargetId = tmp;
  }

  async function handleUpdateLink(e: SubmitEvent) {
    e.preventDefault();
    if (!editingLinkId) return;
    updatingLink = true;
    try {
      await api.updateLink(editingLinkId, {
        source_paper_id: editSourceId,
        target_paper_id: editTargetId,
        relation_type: editLinkType.trim() || 'related',
        note: editLinkNote.trim(),
        bidirectional: editBidirectional,
      });
      editingLinkId = null;
      const refreshed = await api.getPaper(paper.id);
      onUpdated(refreshed);
      await store.refreshAll();
      store.notify('关联已更新', 'success');
    } catch (err) {
      store.notify(err instanceof Error ? err.message : '更新关联失败', 'error');
    } finally {
      updatingLink = false;
    }
  }

  async function handleDeleteLink(linkId: string) {
    if (!window.confirm('确定删除这条论文关联？')) return;
    try {
      await api.deleteLink(linkId);
      const refreshed = await api.getPaper(paper.id);
      onUpdated(refreshed);
      await store.refreshAll();
    } catch (err) {
      store.notify(err instanceof Error ? err.message : '删除关联失败', 'error');
    }
  }
</script>

<div class="h-full overflow-y-auto p-4 space-y-6 bg-white text-sm">
  <!-- Metadata form -->
  <form onsubmit={saveMetadata} class="space-y-3">
    <h3 class="text-xs font-semibold uppercase tracking-wider text-slate-400">论文信息</h3>

    <div>
      <label class="block text-xs text-slate-500 mb-1" for="meta-title">标题</label>
      <input
        id="meta-title"
        type="text"
        bind:value={title}
        class="w-full rounded-lg border border-slate-200 px-2.5 py-1.5 text-sm focus:border-indigo-500 focus:outline-none"
      />
    </div>

    <div>
      <label class="block text-xs text-slate-500 mb-1" for="meta-authors">作者</label>
      <input
        id="meta-authors"
        type="text"
        bind:value={authors}
        class="w-full rounded-lg border border-slate-200 px-2.5 py-1.5 text-sm focus:border-indigo-500 focus:outline-none"
      />
    </div>

    <div class="grid grid-cols-2 gap-2">
      <div>
        <label class="block text-xs text-slate-500 mb-1" for="meta-year">年份</label>
        <input
          id="meta-year"
          type="number"
          bind:value={year}
          class="w-full rounded-lg border border-slate-200 px-2.5 py-1.5 text-sm focus:border-indigo-500 focus:outline-none"
        />
      </div>
      <div>
        <label class="block text-xs text-slate-500 mb-1" for="meta-folder">所在目录</label>
        <select
          id="meta-folder"
          bind:value={folderId}
          class="w-full rounded-lg border border-slate-200 bg-white px-2.5 py-1.5 text-sm focus:border-indigo-500 focus:outline-none"
        >
          <option value="">/ (根目录)</option>
          {#each store.folders as f (f.id)}
            <option value={f.id}>/{f.rel_path}</option>
          {/each}
        </select>
      </div>
    </div>

    <div>
      <label class="block text-xs text-slate-500 mb-1" for="meta-stem">PDF 文件名（同步重命名同目录笔记）</label>
      <div class="flex items-center rounded-lg border border-slate-200 focus-within:border-indigo-500 overflow-hidden">
        <input
          id="meta-stem"
          type="text"
          bind:value={fileStem}
          class="flex-1 px-2.5 py-1.5 text-sm font-mono focus:outline-none"
        />
        <span class="px-2 py-1.5 text-xs text-slate-400 bg-slate-50 border-l border-slate-200">.pdf</span>
      </div>
    </div>

    <div class="text-[11px] font-mono text-slate-400 bg-slate-50 rounded px-2.5 py-1.5 border border-slate-100 break-all">
      PDF: {paper.pdf_rel_path}
    </div>

    <button
      type="submit"
      disabled={savingMeta}
      class="inline-flex items-center gap-1.5 rounded-lg bg-indigo-600 px-3 py-1.5 text-xs font-medium text-white hover:bg-indigo-700 disabled:opacity-50 cursor-pointer"
    >
      <Save class="w-3.5 h-3.5" />
      <span>{savingMeta ? '保存中...' : '保存元信息'}</span>
    </button>
  </form>

  <!-- Tags -->
  <div class="space-y-2 border-t border-slate-100 pt-4">
    <h3 class="text-xs font-semibold uppercase tracking-wider text-slate-400">标签</h3>
    {#if store.tags.length === 0}
      <p class="text-xs text-slate-400">请在文献库左侧边栏先创建标签</p>
    {:else}
      <div class="flex flex-wrap gap-1.5">
        {#each store.tags as tag (tag.id)}
          <button
            type="button"
            class="inline-flex items-center gap-1.5 rounded-full px-2.5 py-1 text-xs border transition-colors cursor-pointer {paper.tags.some((t) => t.id === tag.id)
              ? 'border-transparent text-white font-medium'
              : 'border-slate-200 bg-white text-slate-600 hover:bg-slate-50'}"
            style={paper.tags.some((t) => t.id === tag.id) ? `background-color: ${tag.color}` : ''}
            onclick={() => toggleTag(tag.id)}
          >
            {#if !paper.tags.some((t) => t.id === tag.id)}
              <span class="w-2 h-2 rounded-full" style="background-color: {tag.color}"></span>
            {/if}
            {tag.name}
          </button>
        {/each}
      </div>
    {/if}
  </div>

  <!-- Paper Links -->
  <div class="space-y-3 border-t border-slate-100 pt-4">
    <div class="flex items-center justify-between">
      <h3 class="text-xs font-semibold uppercase tracking-wider text-slate-400 flex items-center gap-1.5">
        <Link2 class="w-3.5 h-3.5" />
        论文连接关系 ({paper.links.length})
      </h3>
    </div>

    <form onsubmit={handleAddLink} class="p-3 rounded-lg bg-slate-50 border border-slate-200 space-y-2.5">
      <div class="grid grid-cols-3 gap-1 rounded-md bg-slate-200/70 p-0.5 text-[11px]">
        <button
          type="button"
          class="rounded py-1 transition-colors cursor-pointer {addDirection === 'outgoing' ? 'bg-white text-indigo-700 font-medium shadow-2xs' : 'text-slate-600'}"
          onclick={() => (addDirection = 'outgoing')}
        >
          指向对方 →
        </button>
        <button
          type="button"
          class="rounded py-1 transition-colors cursor-pointer {addDirection === 'incoming' ? 'bg-white text-indigo-700 font-medium shadow-2xs' : 'text-slate-600'}"
          onclick={() => (addDirection = 'incoming')}
        >
          来自对方 ←
        </button>
        <button
          type="button"
          class="rounded py-1 transition-colors cursor-pointer {addDirection === 'bidirectional' ? 'bg-white text-indigo-700 font-medium shadow-2xs' : 'text-slate-600'}"
          onclick={() => (addDirection = 'bidirectional')}
        >
          双向 ↔
        </button>
      </div>

      <select
        bind:value={targetPaperId}
        required
        class="w-full rounded border border-slate-200 bg-white px-2.5 py-1.5 text-xs focus:border-indigo-500 focus:outline-none"
      >
        <option value="">选择要关联的目标论文...</option>
        {#each otherPapers as op (op.id)}
          <option value={op.id}>{op.title}</option>
        {/each}
      </select>

      <select
        bind:value={relationType}
        class="w-full rounded border border-slate-200 bg-white px-2.5 py-1.5 text-xs focus:border-indigo-500 focus:outline-none"
      >
        {#each RELATION_TYPES as rt}
          <option value={rt.value}>{rt.label}</option>
        {/each}
      </select>

      <textarea
        rows="2"
        bind:value={linkNote}
        placeholder="关系说明 / 边属性（可选）"
        class="w-full rounded border border-slate-200 bg-white px-2.5 py-1.5 text-xs focus:border-indigo-500 focus:outline-none resize-none"
      ></textarea>

      <button
        type="submit"
        disabled={addingLink || !targetPaperId}
        class="inline-flex items-center gap-1 rounded bg-slate-800 px-3 py-1.5 text-xs font-medium text-white hover:bg-slate-900 disabled:opacity-40 cursor-pointer"
      >
        <Plus class="w-3.5 h-3.5" />
        <span>{addingLink ? '添加中...' : '添加关联'}</span>
      </button>
    </form>

    {#if paper.links.length === 0}
      <p class="text-xs text-slate-400">暂无关联论文</p>
    {:else}
      <div class="space-y-2">
        {#each paper.links as link (link.id)}
          {#if editingLinkId === link.id}
            <form
              onsubmit={handleUpdateLink}
              class="rounded-lg border border-indigo-200 bg-indigo-50/40 p-2.5 space-y-2"
            >
              <div class="flex items-center justify-between gap-2">
                <div class="text-xs font-medium text-slate-700 truncate">{link.peer_title}</div>
                <div class="flex items-center gap-1.5 shrink-0">
                  <label class="inline-flex items-center gap-1 text-[11px] text-slate-600 cursor-pointer">
                    <input type="checkbox" bind:checked={editBidirectional} class="accent-indigo-600" />
                    双向
                  </label>
                  {#if !editBidirectional}
                    <button
                      type="button"
                      class="inline-flex items-center gap-1 rounded border border-slate-200 bg-white px-1.5 py-0.5 text-[11px] text-slate-600 hover:bg-slate-100 cursor-pointer"
                      onclick={swapEditDirection}
                    >
                      <ArrowLeftRight class="w-3 h-3" />
                      {editSourceId === paper.id ? '指向对方' : '来自对方'}
                    </button>
                  {/if}
                </div>
              </div>
              <select
                bind:value={editLinkType}
                class="w-full rounded border border-slate-300 bg-white px-2 py-1 text-xs focus:border-indigo-500 focus:outline-none"
              >
                {#each RELATION_TYPES as rt}
                  <option value={rt.value}>{rt.label}</option>
                {/each}
                {#if editLinkType && !RELATION_TYPES.some((rt) => rt.value === editLinkType)}
                  <option value={editLinkType}>{editLinkType}</option>
                {/if}
              </select>
              <textarea
                rows="2"
                bind:value={editLinkNote}
                placeholder="关系说明（可选）"
                class="w-full rounded border border-slate-300 bg-white px-2 py-1 text-xs focus:border-indigo-500 focus:outline-none resize-none"
              ></textarea>
              <div class="flex justify-end gap-1.5">
                <button
                  type="button"
                  class="rounded px-2 py-1 text-xs text-slate-500 hover:bg-slate-200 cursor-pointer"
                  onclick={() => (editingLinkId = null)}
                >
                  取消
                </button>
                <button
                  type="submit"
                  disabled={updatingLink}
                  class="rounded bg-indigo-600 px-2.5 py-1 text-xs font-medium text-white hover:bg-indigo-700 disabled:opacity-50 cursor-pointer"
                >
                  {updatingLink ? '保存中...' : '保存'}
                </button>
              </div>
            </form>
          {:else}
            <div class="rounded-lg border border-slate-200 p-2.5 flex items-start justify-between gap-2 hover:border-indigo-200">
              <div class="min-w-0 flex-1 space-y-1">
                <div class="flex items-center gap-1.5">
                  {#if link.bidirectional}
                    <ArrowLeftRight class="w-3.5 h-3.5 text-amber-500 shrink-0" />
                  {:else if link.direction === 'outgoing'}
                    <ArrowUpRight class="w-3.5 h-3.5 text-indigo-500 shrink-0" />
                  {:else}
                    <ArrowDownLeft class="w-3.5 h-3.5 text-emerald-500 shrink-0" />
                  {/if}
                  <span class="rounded bg-slate-100 px-1.5 py-0.5 text-[10px] font-semibold uppercase text-slate-600">
                    {link.relation_type}
                  </span>
                  <span class="text-[10px] text-slate-400">
                    {link.bidirectional ? '双向' : link.direction === 'outgoing' ? '指向' : '来自'}
                  </span>
                </div>
                <button
                  type="button"
                  class="text-left text-xs font-medium text-slate-800 hover:text-indigo-600 line-clamp-2 cursor-pointer"
                  onclick={() => onOpenPaper(link.peer_paper_id)}
                >
                  {link.peer_title}
                </button>
                {#if link.note}
                  <p class="text-[11px] text-slate-500 whitespace-pre-wrap">{link.note}</p>
                {/if}
              </div>
              <div class="flex items-center gap-1 shrink-0">
                <button
                  type="button"
                  class="p-1.5 rounded text-slate-400 hover:bg-slate-100 hover:text-indigo-600 cursor-pointer"
                  title="编辑关联"
                  onclick={() =>
                    startEditLink(
                      link.id,
                      link.source_paper_id,
                      link.target_paper_id,
                      link.relation_type,
                      link.note,
                      link.bidirectional
                    )}
                >
                  <Pencil class="w-3.5 h-3.5" />
                </button>
                <span class="mx-0.5 h-3.5 w-px bg-slate-200" aria-hidden="true"></span>
                <button
                  type="button"
                  class="p-1.5 rounded text-slate-400 hover:bg-red-50 hover:text-red-600 cursor-pointer"
                  title="删除关联"
                  onclick={() => handleDeleteLink(link.id)}
                >
                  <Trash2 class="w-3.5 h-3.5" />
                </button>
              </div>
            </div>
          {/if}
        {/each}
      </div>
    {/if}
  </div>
</div>
