<script lang="ts">
  import DOMPurify from 'dompurify';
  import katex from 'katex';
  import { BookmarkPlus, Check, Columns2, Edit3, Eye, Loader2 } from 'lucide-svelte';
  import { marked } from 'marked';
  import { onDestroy } from 'svelte';
  import { api } from '../lib/api';

  interface Props {
    paperId: string;
    currentPage: number;
    onJumpPage: (page: number) => void;
    onSaved?: () => void;
  }

  let { paperId, currentPage, onJumpPage, onSaved }: Props = $props();

  let content = $state('');
  let noteRelPath = $state('');
  let mode = $state<'edit' | 'preview' | 'split'>('split');
  let saveState = $state<'idle' | 'saving' | 'saved' | 'error'>('idle');
  let textareaEl = $state<HTMLTextAreaElement | null>(null);

  let saveTimer: ReturnType<typeof setTimeout> | null = null;
  let loadedForPaper = '';

  $effect(() => {
    const id = paperId;
    if (id && id !== loadedForPaper) {
      loadNote(id);
    }
  });

  onDestroy(() => {
    if (saveTimer) clearTimeout(saveTimer);
  });

  async function loadNote(id: string) {
    loadedForPaper = id;
    saveState = 'idle';
    try {
      const res = await api.getNote(id);
      if (loadedForPaper === id) {
        content = res.content;
        noteRelPath = res.note_rel_path;
      }
    } catch (err) {
      console.error('Failed to load note:', err);
    }
  }

  function scheduleSave(nextContent: string) {
    content = nextContent;
    saveState = 'saving';
    if (saveTimer) clearTimeout(saveTimer);
    const targetId = paperId;
    saveTimer = setTimeout(async () => {
      try {
        await api.saveNote(targetId, nextContent);
        if (paperId === targetId) {
          saveState = 'saved';
          onSaved?.();
        }
      } catch {
        if (paperId === targetId) {
          saveState = 'error';
        }
      }
    }, 750);
  }

  function insertPageRef() {
    const snippet = `[p.${currentPage}](#page=${currentPage}) `;
    if (!textareaEl) {
      scheduleSave(content + snippet);
      return;
    }
    const start = textareaEl.selectionStart;
    const end = textareaEl.selectionEnd;
    const next = content.slice(0, start) + snippet + content.slice(end);
    scheduleSave(next);
    requestAnimationFrame(() => {
      if (textareaEl) {
        textareaEl.focus();
        const pos = start + snippet.length;
        textareaEl.setSelectionRange(pos, pos);
      }
    });
  }

  function renderMarkdownWithMath(md: string): string {
    // Protect display math $$...$$ and inline math $...$ before markdown parsing
    const mathBlocks: string[] = [];
    let processed = md.replace(/\$\$([\s\S]+?)\$\$/g, (_, expr) => {
      const idx = mathBlocks.length;
      try {
        mathBlocks.push(katex.renderToString(expr.trim(), { displayMode: true, throwOnError: false }));
      } catch {
        mathBlocks.push(`<code>${expr}</code>`);
      }
      return `@@MATH_BLOCK_${idx}@@`;
    });

    processed = processed.replace(/(?<!\$)\$(?!\$)([^\n$]+?)\$(?!\$)/g, (_, expr) => {
      const idx = mathBlocks.length;
      try {
        mathBlocks.push(katex.renderToString(expr.trim(), { displayMode: false, throwOnError: false }));
      } catch {
        mathBlocks.push(`<code>${expr}</code>`);
      }
      return `@@MATH_BLOCK_${idx}@@`;
    });

    const rawHtml = marked.parse(processed, { async: false }) as string;
    const restored = rawHtml.replace(/@@MATH_BLOCK_(\d+)@@/g, (_, idx) => mathBlocks[Number(idx)] ?? '');
    return DOMPurify.sanitize(restored, {
      ADD_TAGS: ['math', 'semantics', 'mrow', 'mi', 'mo', 'mn', 'msup', 'msub', 'mfrac', 'annotation'],
      ADD_ATTR: ['href', 'target', 'aria-hidden', 'style'],
    });
  }

  let renderedHtml = $derived(renderMarkdownWithMath(content));

  function handlePreviewClick(e: MouseEvent) {
    const target = (e.target as HTMLElement | null)?.closest('a');
    if (!target) return;
    const href = target.getAttribute('href');
    if (href && href.startsWith('#page=')) {
      e.preventDefault();
      const targetPage = Number.parseInt(href.slice('#page='.length), 10);
      if (!Number.isNaN(targetPage) && targetPage >= 1) {
        onJumpPage(targetPage);
      }
    }
  }
</script>

<div class="flex flex-col h-full bg-white overflow-hidden">
  <!-- Note toolbar -->
  <div class="h-10 shrink-0 px-3 border-b border-slate-200 flex items-center justify-between gap-2 text-xs">
    <div class="flex items-center gap-1">
      <button
        type="button"
        class="inline-flex items-center gap-1 rounded px-2 py-1 cursor-pointer {mode === 'edit' ? 'bg-indigo-50 text-indigo-700 font-medium' : 'text-slate-600 hover:bg-slate-100'}"
        onclick={() => (mode = 'edit')}
      >
        <Edit3 class="w-3.5 h-3.5" />
        编辑
      </button>
      <button
        type="button"
        class="inline-flex items-center gap-1 rounded px-2 py-1 cursor-pointer {mode === 'split' ? 'bg-indigo-50 text-indigo-700 font-medium' : 'text-slate-600 hover:bg-slate-100'}"
        onclick={() => (mode = 'split')}
      >
        <Columns2 class="w-3.5 h-3.5" />
        双栏
      </button>
      <button
        type="button"
        class="inline-flex items-center gap-1 rounded px-2 py-1 cursor-pointer {mode === 'preview' ? 'bg-indigo-50 text-indigo-700 font-medium' : 'text-slate-600 hover:bg-slate-100'}"
        onclick={() => (mode = 'preview')}
      >
        <Eye class="w-3.5 h-3.5" />
        预览
      </button>
    </div>

    <div class="flex items-center gap-2">
      <button
        type="button"
        class="inline-flex items-center gap-1 rounded border border-indigo-200 bg-indigo-50 px-2 py-1 text-indigo-700 hover:bg-indigo-100 cursor-pointer"
        title="插入当前 PDF 页码引用，预览点击可跳页"
        onclick={insertPageRef}
      >
        <BookmarkPlus class="w-3.5 h-3.5" />
        <span>引用 p.{currentPage}</span>
      </button>

      <span class="text-[11px] text-slate-400 min-w-14 text-right">
        {#if saveState === 'saving'}
          <span class="inline-flex items-center gap-1 text-amber-600">
            <Loader2 class="w-3 h-3 animate-spin" />
            保存中
          </span>
        {:else if saveState === 'saved'}
          <span class="inline-flex items-center gap-1 text-emerald-600">
            <Check class="w-3 h-3" />
            已保存
          </span>
        {:else if saveState === 'error'}
          <span class="text-red-600">保存失败</span>
        {/if}
      </span>
    </div>
  </div>

  {#if noteRelPath}
    <div class="px-3 py-1 bg-slate-50 border-b border-slate-100 text-[11px] font-mono text-slate-400 truncate">
      {noteRelPath}
    </div>
  {/if}

  <!-- Editor & Preview body -->
  <div class="flex-1 flex flex-col overflow-hidden">
    {#if mode === 'edit' || mode === 'split'}
      <textarea
        bind:this={textareaEl}
        value={content}
        oninput={(e) => scheduleSave((e.currentTarget as HTMLTextAreaElement).value)}
        placeholder="用 Markdown 写下你的阅读笔记（支持 $KaTeX$ 公式与 [p.N](#page=N) 页码跳转）..."
        class="w-full {mode === 'split' ? 'h-1/2 border-b border-slate-200' : 'flex-1'} resize-none p-4 font-mono text-sm text-slate-800 focus:outline-none leading-relaxed"
      ></textarea>
    {/if}

    {#if mode === 'preview' || mode === 'split'}
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div
        class="{mode === 'split' ? 'h-1/2' : 'flex-1'} overflow-y-auto p-4 markdown-body"
        onclick={handlePreviewClick}
      >
        {#if content.trim()}
          {@html renderedHtml}
        {:else}
          <p class="text-sm text-slate-400 italic">暂无笔记内容，开始输入即可自动保存到论文同级目录。</p>
        {/if}
      </div>
    {/if}
  </div>
</div>
