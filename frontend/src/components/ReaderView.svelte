<script lang="ts">
  import {
    ArrowLeft,
    Info,
    NotebookPen,
    PanelRightClose,
    PanelRightOpen,
  } from 'lucide-svelte';
  import { onDestroy } from 'svelte';
  import { api } from '../lib/api';
  import { store } from '../lib/stores.svelte';
  import type { PaperDetail } from '../lib/types';
  import NoteEditor from './NoteEditor.svelte';
  import PaperMetaPanel from './PaperMetaPanel.svelte';
  import PdfViewer from './PdfViewer.svelte';

  interface Props {
    paperId: string;
  }

  let { paperId }: Props = $props();

  let paper = $state<PaperDetail | null>(null);
  let currentPage = $state(1);
  let rightTab = $state<'note' | 'meta'>('note');
  let showRightPane = $state(false);
  let splitRatio = $state(58); // left PDF pane percentage
  let dragging = $state(false);
  let containerEl = $state<HTMLDivElement | null>(null);

  let pageSaveTimer: ReturnType<typeof setTimeout> | null = null;

  $effect(() => {
    const id = paperId;
    if (id) {
      loadPaper(id);
    }
  });

  onDestroy(() => {
    if (pageSaveTimer) clearTimeout(pageSaveTimer);
  });

  async function loadPaper(id: string) {
    try {
      const detail = await api.getPaper(id);
      if (paperId === id) {
        paper = detail;
        currentPage = Math.max(1, detail.last_read_page || 1);
      }
    } catch (err) {
      store.notify(err instanceof Error ? err.message : '加载论文失败', 'error');
    }
  }

  function handlePageChange(nextPage: number) {
    currentPage = nextPage;
    const targetId = paperId;
    if (pageSaveTimer) clearTimeout(pageSaveTimer);
    pageSaveTimer = setTimeout(() => {
      api.updatePaper(targetId, { last_read_page: nextPage }).catch(() => {});
    }, 600);
  }

  function startDrag(e: MouseEvent) {
    e.preventDefault();
    dragging = true;
    const onMove = (ev: MouseEvent) => {
      if (!containerEl) return;
      const rect = containerEl.getBoundingClientRect();
      const pct = ((ev.clientX - rect.left) / rect.width) * 100;
      splitRatio = Math.max(30, Math.min(75, pct));
    };
    const onUp = () => {
      dragging = false;
      window.removeEventListener('mousemove', onMove);
      window.removeEventListener('mouseup', onUp);
    };
    window.addEventListener('mousemove', onMove);
    window.addEventListener('mouseup', onUp);
  }
</script>

<div class="flex-1 flex flex-col h-full overflow-hidden bg-white">
  <!-- Reader header -->
  <div class="h-11 shrink-0 border-b border-slate-200 px-3 flex items-center justify-between gap-3 bg-slate-50">
    <div class="flex items-center gap-2 min-w-0">
      <button
        type="button"
        class="inline-flex items-center gap-1 rounded-md px-2 py-1 text-xs text-slate-600 hover:bg-slate-200/70 cursor-pointer shrink-0"
        onclick={() => {
          store.view = 'library';
          store.refreshPapers();
        }}
      >
        <ArrowLeft class="w-3.5 h-3.5" />
        返回文献库
      </button>
      <span class="text-slate-300">|</span>
      <h2 class="text-sm font-semibold text-slate-800 truncate">
        {paper?.title ?? '加载中...'}
      </h2>
    </div>

    <!-- Right panel switcher (reserved slot for future Markdown fulltext / Translation tabs) -->
    <div class="flex items-center gap-1 shrink-0">
      <button
        type="button"
        class="inline-flex items-center gap-1.5 rounded-md px-2.5 py-1 text-xs font-medium cursor-pointer {showRightPane && rightTab === 'note'
          ? 'bg-white text-indigo-700 shadow-xs border border-slate-200'
          : 'text-slate-600 hover:bg-slate-200/60'}"
        onclick={() => {
          rightTab = 'note';
          showRightPane = true;
        }}
      >
        <NotebookPen class="w-3.5 h-3.5" />
        Markdown 笔记
      </button>
      <button
        type="button"
        class="inline-flex items-center gap-1.5 rounded-md px-2.5 py-1 text-xs font-medium cursor-pointer {showRightPane && rightTab === 'meta'
          ? 'bg-white text-indigo-700 shadow-xs border border-slate-200'
          : 'text-slate-600 hover:bg-slate-200/60'}"
        onclick={() => {
          rightTab = 'meta';
          showRightPane = true;
        }}
      >
        <Info class="w-3.5 h-3.5" />
        信息与关联 ({paper?.links.length ?? 0})
      </button>
      <button
        type="button"
        class="p-1.5 rounded-md text-slate-500 hover:bg-slate-200/70 hover:text-slate-800 cursor-pointer ml-1"
        title={showRightPane ? '隐藏右侧笔记栏' : '展开右侧笔记栏'}
        onclick={() => (showRightPane = !showRightPane)}
      >
        {#if showRightPane}
          <PanelRightClose class="w-4 h-4" />
        {:else}
          <PanelRightOpen class="w-4 h-4" />
        {/if}
      </button>
    </div>
  </div>

  <!-- Split panes -->
  <div
    bind:this={containerEl}
    class="flex-1 flex overflow-hidden {dragging ? 'select-none cursor-col-resize' : ''}"
  >
    <div style="width: {showRightPane ? `${splitRatio}%` : '100%'}" class="h-full overflow-hidden">
      {#if paper}
        <PdfViewer
          pdfUrl={api.paperPdfUrl(paper.id)}
          page={currentPage}
          onPageChange={handlePageChange}
        />
      {/if}
    </div>

    {#if showRightPane}
      <!-- Resizer -->
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div
        class="w-1.5 shrink-0 bg-slate-200 hover:bg-indigo-400 transition-colors cursor-col-resize"
        onmousedown={startDrag}
        title="拖拽调整左右分栏宽度"
      ></div>

      <div style="width: {100 - splitRatio}%" class="h-full overflow-hidden">
        {#if paper}
          {#if rightTab === 'note'}
            <NoteEditor
              paperId={paper.id}
              {currentPage}
              onJumpPage={handlePageChange}
              onSaved={() => {
                if (paper && !paper.has_note) {
                  paper = { ...paper, has_note: true };
                }
              }}
            />
          {:else}
            <PaperMetaPanel
              {paper}
              onUpdated={(updated) => (paper = updated)}
              onOpenPaper={(id) => store.openReader(id)}
            />
          {/if}
        {/if}
      </div>
    {/if}
  </div>
</div>
