<script lang="ts">
  import { Download, FileUp, Link, Loader2, Upload, X } from 'lucide-svelte';
  import { api } from '../lib/api';
  import { store } from '../lib/stores.svelte';

  interface Props {
    open: boolean;
    onClose: () => void;
  }

  let { open, onClose }: Props = $props();

  let mode = $state<'url' | 'upload'>('url');
  let url = $state('');
  let selectedFile = $state<File | null>(null);
  let dragOver = $state(false);
  let fileInputEl = $state<HTMLInputElement | null>(null);

  let title = $state('');
  let authors = $state('');
  let year = $state<number | null>(null);
  let folderId = $state<string>('');
  let selectedTagIds = $state<string[]>([]);
  let submitting = $state(false);
  let error = $state('');

  $effect(() => {
    if (open) {
      folderId =
        store.selectedFolderId && store.selectedFolderId !== 'root'
          ? store.selectedFolderId
          : '';
      error = '';
    }
  });

  function toggleTag(id: string) {
    if (selectedTagIds.includes(id)) {
      selectedTagIds = selectedTagIds.filter((t) => t !== id);
    } else {
      selectedTagIds = [...selectedTagIds, id];
    }
  }

  function handleFilePick(files: FileList | null) {
    if (!files || files.length === 0) return;
    const f = files[0];
    if (!f.name.toLowerCase().endsWith('.pdf') && f.type !== 'application/pdf') {
      error = '请选择 PDF 文件';
      return;
    }
    selectedFile = f;
    error = '';
  }

  function handleDrop(e: DragEvent) {
    e.preventDefault();
    dragOver = false;
    handleFilePick(e.dataTransfer?.files ?? null);
  }

  function formatSize(bytes: number): string {
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
  }

  async function handleSubmit(e: SubmitEvent) {
    e.preventDefault();
    const validYear = typeof year === 'number' && Number.isFinite(year) ? Math.trunc(year) : null;

    if (mode === 'url') {
      if (!url.trim()) {
        error = '请输入 PDF 链接';
        return;
      }
    } else if (!selectedFile) {
      error = '请选择或拖拽一个本地 PDF 文件';
      return;
    }

    submitting = true;
    error = '';
    try {
      const paper =
        mode === 'url'
          ? await api.importPaperUrl({
              url: url.trim(),
              folder_id: folderId || null,
              title: title.trim() || undefined,
              authors: authors.trim() || undefined,
              year: validYear,
              tag_ids: selectedTagIds,
            })
          : await api.uploadPaper({
              file: selectedFile!,
              folder_id: folderId || null,
              title: title.trim() || undefined,
              authors: authors.trim() || undefined,
              year: validYear,
              tag_ids: selectedTagIds,
            });

      await store.refreshAll();
      store.notify(`已入库：${paper.title}`, 'success');
      url = '';
      selectedFile = null;
      title = '';
      authors = '';
      year = null;
      selectedTagIds = [];
      onClose();
    } catch (err) {
      error = err instanceof Error ? err.message : '导入失败';
    } finally {
      submitting = false;
    }
  }
</script>

{#if open}
  <div
    class="fixed inset-0 z-50 flex items-center justify-center bg-slate-900/40 backdrop-blur-[1px] p-4"
    role="dialog"
    aria-modal="true"
  >
    <div class="w-full max-w-lg rounded-xl bg-white shadow-xl border border-slate-200 overflow-hidden">
      <div class="flex items-center justify-between px-5 py-3.5 border-b border-slate-100">
        <div class="flex items-center gap-2 font-semibold text-slate-800">
          {#if mode === 'url'}
            <Download class="w-4 h-4 text-indigo-600" />
            <span>导入论文 PDF</span>
          {:else}
            <Upload class="w-4 h-4 text-indigo-600" />
            <span>导入论文 PDF</span>
          {/if}
        </div>
        <button
          type="button"
          class="p-1 rounded-md text-slate-400 hover:text-slate-600 hover:bg-slate-100 cursor-pointer"
          onclick={onClose}
        >
          <X class="w-4 h-4" />
        </button>
      </div>

      <!-- Mode tabs -->
      <div class="px-5 pt-4">
        <div class="grid grid-cols-2 rounded-lg bg-slate-100 p-1 text-xs font-medium">
          <button
            type="button"
            class="inline-flex items-center justify-center gap-1.5 rounded-md py-1.5 transition-colors cursor-pointer {mode === 'url'
              ? 'bg-white text-indigo-700 shadow-xs'
              : 'text-slate-600 hover:text-slate-800'}"
            onclick={() => {
              mode = 'url';
              error = '';
            }}
          >
            <Link class="w-3.5 h-3.5" />
            PDF 链接下载
          </button>
          <button
            type="button"
            class="inline-flex items-center justify-center gap-1.5 rounded-md py-1.5 transition-colors cursor-pointer {mode === 'upload'
              ? 'bg-white text-indigo-700 shadow-xs'
              : 'text-slate-600 hover:text-slate-800'}"
            onclick={() => {
              mode = 'upload';
              error = '';
            }}
          >
            <FileUp class="w-3.5 h-3.5" />
            本地 PDF 上传
          </button>
        </div>
      </div>

      <form onsubmit={handleSubmit} class="p-5 space-y-4">
        {#if mode === 'url'}
          <div>
            <label class="block text-xs font-medium text-slate-600 mb-1" for="import-url">
              PDF 链接（支持直链或 arXiv 摘要页链接）
            </label>
            <input
              id="import-url"
              type="url"
              required
              bind:value={url}
              placeholder="https://arxiv.org/abs/1706.03762 或 https://.../paper.pdf"
              class="w-full rounded-lg border border-slate-300 px-3 py-2 text-sm focus:border-indigo-500 focus:outline-none"
            />
          </div>
        {:else}
          <div>
            <span class="block text-xs font-medium text-slate-600 mb-1">
              选择或拖拽本地 PDF 文件（适合 SSRN / IEEE 等需登录站点）
            </span>
            <!-- svelte-ignore a11y_click_events_have_key_events -->
            <!-- svelte-ignore a11y_no_static_element_interactions -->
            <div
              class="rounded-lg border-2 border-dashed p-5 text-center transition-colors cursor-pointer {dragOver
                ? 'border-indigo-500 bg-indigo-50/70'
                : 'border-slate-300 bg-slate-50 hover:border-indigo-400'}"
              ondragover={(e) => {
                e.preventDefault();
                dragOver = true;
              }}
              ondragleave={() => (dragOver = false)}
              ondrop={handleDrop}
              onclick={() => fileInputEl?.click()}
            >
              <input
                bind:this={fileInputEl}
                type="file"
                accept="application/pdf,.pdf"
                class="hidden"
                onchange={(e) => handleFilePick((e.currentTarget as HTMLInputElement).files)}
              />
              {#if selectedFile}
                <div class="space-y-1">
                  <p class="text-sm font-medium text-indigo-700 truncate">{selectedFile.name}</p>
                  <p class="text-xs text-slate-500">{formatSize(selectedFile.size)} · 点击可重新选择</p>
                </div>
              {:else}
                <div class="space-y-1">
                  <FileUp class="w-6 h-6 text-slate-400 mx-auto" />
                  <p class="text-xs text-slate-600">将 PDF 拖到这里，或点击选择文件</p>
                  <p class="text-[11px] text-slate-400">最大支持 100 MB</p>
                </div>
              {/if}
            </div>
          </div>
        {/if}

        <div class="grid grid-cols-2 gap-3">
          <div>
            <label class="block text-xs font-medium text-slate-600 mb-1" for="import-folder">
              保存目录
            </label>
            <select
              id="import-folder"
              bind:value={folderId}
              class="w-full rounded-lg border border-slate-300 bg-white px-3 py-2 text-sm focus:border-indigo-500 focus:outline-none"
            >
              <option value="">/ (库根目录)</option>
              {#each store.folders as f (f.id)}
                <option value={f.id}>/{f.rel_path}</option>
              {/each}
            </select>
          </div>
          <div>
            <label class="block text-xs font-medium text-slate-600 mb-1" for="import-year">
              年份（可选）
            </label>
            <input
              id="import-year"
              type="number"
              bind:value={year}
              placeholder="2025"
              class="w-full rounded-lg border border-slate-300 px-3 py-2 text-sm focus:border-indigo-500 focus:outline-none"
            />
          </div>
        </div>

        <div>
          <label class="block text-xs font-medium text-slate-600 mb-1" for="import-title">
            标题（留空则自动从 PDF / 文件名提取）
          </label>
          <input
            id="import-title"
            type="text"
            bind:value={title}
            placeholder="Attention Is All You Need"
            class="w-full rounded-lg border border-slate-300 px-3 py-2 text-sm focus:border-indigo-500 focus:outline-none"
          />
        </div>

        <div>
          <label class="block text-xs font-medium text-slate-600 mb-1" for="import-authors">
            作者（可选）
          </label>
          <input
            id="import-authors"
            type="text"
            bind:value={authors}
            placeholder="Ashish Vaswani et al."
            class="w-full rounded-lg border border-slate-300 px-3 py-2 text-sm focus:border-indigo-500 focus:outline-none"
          />
        </div>

        {#if store.tags.length > 0}
          <div>
            <span class="block text-xs font-medium text-slate-600 mb-1.5">标签</span>
            <div class="flex flex-wrap gap-1.5">
              {#each store.tags as tag (tag.id)}
                <button
                  type="button"
                  class="inline-flex items-center gap-1.5 rounded-full px-2.5 py-1 text-xs border transition-colors cursor-pointer {selectedTagIds.includes(tag.id)
                    ? 'border-indigo-500 bg-indigo-50 text-indigo-700 font-medium'
                    : 'border-slate-200 bg-white text-slate-600 hover:bg-slate-50'}"
                  onclick={() => toggleTag(tag.id)}
                >
                  <span class="w-2 h-2 rounded-full" style="background-color: {tag.color}"></span>
                  {tag.name}
                </button>
              {/each}
            </div>
          </div>
        {/if}

        {#if error}
          <div class="rounded-lg bg-red-50 border border-red-200 px-3 py-2 text-xs text-red-700">
            {error}
          </div>
        {/if}

        <div class="flex items-center justify-end gap-2 pt-2">
          <button
            type="button"
            class="rounded-lg border border-slate-200 px-4 py-2 text-sm text-slate-600 hover:bg-slate-50 cursor-pointer"
            onclick={onClose}
            disabled={submitting}
          >
            取消
          </button>
          <button
            type="submit"
            class="inline-flex items-center gap-2 rounded-lg bg-indigo-600 px-4 py-2 text-sm font-medium text-white hover:bg-indigo-700 disabled:opacity-60 cursor-pointer"
            disabled={submitting}
          >
            {#if submitting}
              <Loader2 class="w-4 h-4 animate-spin" />
              <span>{mode === 'url' ? '正在下载...' : '正在上传...'}</span>
            {:else if mode === 'url'}
              <Download class="w-4 h-4" />
              <span>下载并保存</span>
            {:else}
              <Upload class="w-4 h-4" />
              <span>上传并保存</span>
            {/if}
          </button>
        </div>
      </form>
    </div>
  </div>
{/if}
