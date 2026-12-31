<script lang="ts">
  import {
    ChevronLeft,
    ChevronRight,
    ListTree,
    Maximize2,
    ZoomIn,
    ZoomOut,
  } from 'lucide-svelte';
  import { onDestroy, onMount, tick, untrack } from 'svelte';
  import type { OutlineNode, PageSize, TextLineBox } from '../lib/mupdf.worker';
  import MuPdfWorker from '../lib/mupdf.worker?worker';

  interface Props {
    pdfUrl: string;
    page: number;
    onPageChange: (page: number) => void;
    onTotalPages?: (total: number) => void;
  }

  let { pdfUrl, page, onPageChange, onTotalPages }: Props = $props();

  let scrollEl = $state<HTMLDivElement | null>(null);

  let worker: Worker | null = null;
  let workerReady = $state(false);
  let docLoadedUrl = $state('');
  let numPages = $state(0);
  let pageSizes = $state<PageSize[]>([]);
  let scale = $state(1.1);
  let loading = $state(false);
  let error = $state('');
  let pageInput = $state('1');
  let showOutline = $state(false);
  let outline = $state<OutlineNode[]>([]);

  // Per-page DOM refs and text layers
  const pageSlotEls = new Map<number, HTMLDivElement>();
  const canvasEls = new Map<number, HTMLCanvasElement>();
  let textLinesByPage = $state<Record<number, TextLineBox[]>>({});

  // Track which pages are already rendered at the current scale
  const renderedAtScale = new Map<number, number>();
  const renderingPages = new Set<number>();
  const visiblePages = new Set<number>();

  let reqId = 0;
  let loadSeq = 0;
  let scaleVersion = 0;
  let lastReportedPage = 1;
  let observer: IntersectionObserver | null = null;

  const pending = new Map<
    number,
    { resolve: (data: Record<string, unknown>) => void; reject: (err: Error) => void }
  >();

  function callWorker(payload: Record<string, unknown>): Promise<Record<string, unknown>> {
    if (!worker) return Promise.reject(new Error('MuPDF worker not initialized'));
    const id = ++reqId;
    return new Promise((resolve, reject) => {
      pending.set(id, { resolve, reject });
      worker!.postMessage({ ...payload, id });
    });
  }

  function registerSlot(el: HTMLDivElement, pageNum: number) {
    pageSlotEls.set(pageNum, el);
    observer?.observe(el);
    return {
      destroy() {
        observer?.unobserve(el);
        pageSlotEls.delete(pageNum);
      },
    };
  }

  function registerCanvas(el: HTMLCanvasElement, pageNum: number) {
    canvasEls.set(pageNum, el);
    if (visiblePages.has(pageNum)) {
      void ensurePageRendered(pageNum);
    }
    return {
      destroy() {
        canvasEls.delete(pageNum);
      },
    };
  }

  onMount(() => {
    worker = new MuPdfWorker();
    worker.onmessage = (event: MessageEvent<Record<string, unknown>>) => {
      const data = event.data;
      if (data.type === 'ready') {
        workerReady = true;
        return;
      }
      const id = data.id as number;
      const entry = pending.get(id);
      if (!entry) return;
      pending.delete(id);
      if (data.type === 'error') {
        entry.reject(new Error(String(data.message || 'MuPDF error')));
      } else {
        entry.resolve(data);
      }
    };
    worker.onerror = (ev) => {
      error = ev.message || 'MuPDF WASM Worker 加载失败';
      loading = false;
    };
  });

  onDestroy(() => {
    observer?.disconnect();
    if (worker) {
      worker.terminate();
      worker = null;
    }
    for (const entry of pending.values()) {
      entry.reject(new Error('Component destroyed'));
    }
    pending.clear();
  });

  $effect(() => {
    pageInput = String(page);
  });

  // Load document when worker is ready and URL changes
  $effect(() => {
    const ready = workerReady;
    const url = pdfUrl;
    if (!ready || !url) return;
    untrack(() => {
      loadDocument(url);
    });
  });

  // External page jump (e.g. clicking [p.N](#page=N) in Markdown notes)
  $effect(() => {
    const target = page;
    const loaded = docLoadedUrl;
    if (!loaded || target === lastReportedPage) return;
    untrack(() => {
      scrollToPage(target);
    });
  });

  // Re-render visible pages when zoom scale changes
  $effect(() => {
    const _s = scale;
    const loaded = docLoadedUrl;
    if (!loaded) return;
    untrack(() => {
      scaleVersion++;
      renderedAtScale.clear();
      textLinesByPage = {};
      for (const p of visiblePages) {
        void ensurePageRendered(p);
      }
    });
  });

  function setupObserver() {
    observer?.disconnect();
    if (!scrollEl) return;

    observer = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          const pageNum = Number((entry.target as HTMLElement).dataset.page);
          if (!pageNum) continue;
          if (entry.isIntersecting) {
            visiblePages.add(pageNum);
            void ensurePageRendered(pageNum);
          } else {
            visiblePages.delete(pageNum);
          }
        }
      },
      {
        root: scrollEl,
        rootMargin: '500px 0px',
        threshold: 0.01,
      }
    );

    for (const el of pageSlotEls.values()) {
      observer.observe(el);
    }
  }

  async function loadDocument(url: string) {
    const seq = ++loadSeq;
    loading = true;
    error = '';
    outline = [];
    pageSizes = [];
    textLinesByPage = {};
    docLoadedUrl = '';
    renderedAtScale.clear();
    renderingPages.clear();
    visiblePages.clear();

    try {
      const absoluteUrl = new URL(url, window.location.origin).toString();
      const res = await callWorker({ type: 'load', url: absoluteUrl });
      if (seq !== loadSeq) return;

      const total = res.numPages as number;
      numPages = total;
      pageSizes = (res.pageSizes as PageSize[]) ?? [];
      outline = (res.outline as OutlineNode[]) ?? [];
      docLoadedUrl = url;
      onTotalPages?.(total);

      const initialPage = Math.max(1, Math.min(total, page));
      lastReportedPage = initialPage;
      if (initialPage !== page) {
        onPageChange(initialPage);
      }

      loading = false;
      await tick();
      setupObserver();
      scrollToPage(initialPage, 'instant');
    } catch (err) {
      if (seq === loadSeq) {
        error = err instanceof Error ? err.message : 'PDF 加载失败';
        loading = false;
      }
    }
  }

  async function ensurePageRendered(pageNum: number) {
    if (!docLoadedUrl) return;
    const myVersion = scaleVersion;
    if (renderedAtScale.get(pageNum) === myVersion || renderingPages.has(pageNum)) {
      return;
    }

    const canvas = canvasEls.get(pageNum);
    if (!canvas) return;

    renderingPages.add(pageNum);
    const currentScale = scale;
    const outputScale = Math.min(Math.max(window.devicePixelRatio || 1, 2), 3);

    try {
      const res = await callWorker({
        type: 'render',
        page: pageNum,
        scale: currentScale,
        outputScale,
      });
      if (myVersion !== scaleVersion) return;

      const targetCanvas = canvasEls.get(pageNum);
      if (!targetCanvas) return;

      const width = res.width as number;
      const height = res.height as number;
      const cssWidth = res.cssWidth as number;
      const cssHeight = res.cssHeight as number;
      const pixels = new Uint8ClampedArray(res.pixels as ArrayBuffer);

      targetCanvas.width = width;
      targetCanvas.height = height;
      targetCanvas.style.width = `${cssWidth}px`;
      targetCanvas.style.height = `${cssHeight}px`;

      const ctx = targetCanvas.getContext('2d');
      if (ctx) {
        const imgData = new ImageData(pixels, width, height);
        ctx.putImageData(imgData, 0, 0);
      }

      renderedAtScale.set(pageNum, myVersion);
      textLinesByPage = {
        ...textLinesByPage,
        [pageNum]: (res.textLines as TextLineBox[]) ?? [],
      };
    } catch (err) {
      console.error(`MuPDF render page ${pageNum} error:`, err);
    } finally {
      renderingPages.delete(pageNum);
    }
  }

  function scrollToPage(target: number, behavior: ScrollBehavior = 'smooth') {
    const clamped = Math.max(1, Math.min(numPages || 1, target));
    lastReportedPage = clamped;
    const el = pageSlotEls.get(clamped);
    if (el) {
      el.scrollIntoView({ behavior, block: 'start' });
    }
    void ensurePageRendered(clamped);
  }

  let scrollRaf = 0;
  function handleScroll() {
    if (scrollRaf || !scrollEl || numPages === 0) return;
    scrollRaf = requestAnimationFrame(() => {
      scrollRaf = 0;
      if (!scrollEl) return;
      const containerRect = scrollEl.getBoundingClientRect();
      const midY = containerRect.top + containerRect.height * 0.35;

      let bestPage = lastReportedPage;
      let bestDist = Infinity;

      for (const [p, el] of pageSlotEls) {
        const r = el.getBoundingClientRect();
        if (r.top <= midY && r.bottom >= midY) {
          bestPage = p;
          break;
        }
        const dist = Math.min(Math.abs(r.top - midY), Math.abs(r.bottom - midY));
        if (dist < bestDist) {
          bestDist = dist;
          bestPage = p;
        }
      }

      if (bestPage !== lastReportedPage) {
        lastReportedPage = bestPage;
        pageInput = String(bestPage);
        onPageChange(bestPage);
      }
    });
  }

  function fitWidth() {
    if (!scrollEl || pageSizes.length === 0) return;
    const baseWidth = pageSizes[Math.max(0, page - 1)]?.width ?? pageSizes[0].width;
    const available = scrollEl.clientWidth - 48;
    if (available > 200 && baseWidth > 0) {
      scale = Number(Math.max(0.5, Math.min(3, available / baseWidth)).toFixed(2));
    }
  }

  function goToPage(target: number) {
    if (!numPages) return;
    const clamped = Math.max(1, Math.min(numPages, target));
    pageInput = String(clamped);
    if (clamped !== page) {
      onPageChange(clamped);
    }
    scrollToPage(clamped);
  }

  function handlePageSubmit(e: SubmitEvent) {
    e.preventDefault();
    const parsed = Number.parseInt(pageInput, 10);
    if (!Number.isNaN(parsed)) {
      goToPage(parsed);
    } else {
      pageInput = String(page);
    }
  }
</script>

<div class="flex flex-col h-full bg-slate-200/70 overflow-hidden">
  <!-- PDF toolbar -->
  <div class="h-10 shrink-0 bg-white border-b border-slate-200 px-3 flex items-center justify-between gap-2 text-xs">
    <div class="flex items-center gap-1">
      {#if outline.length > 0}
        <button
          type="button"
          class="p-1.5 rounded hover:bg-slate-100 cursor-pointer {showOutline ? 'bg-indigo-50 text-indigo-700' : 'text-slate-600'}"
          title="PDF 目录大纲"
          onclick={() => (showOutline = !showOutline)}
        >
          <ListTree class="w-4 h-4" />
        </button>
      {/if}

      <button
        type="button"
        class="p-1.5 rounded hover:bg-slate-100 text-slate-600 disabled:opacity-40 cursor-pointer"
        disabled={page <= 1}
        onclick={() => goToPage(page - 1)}
        title="上一页"
      >
        <ChevronLeft class="w-4 h-4" />
      </button>

      <form onsubmit={handlePageSubmit} class="flex items-center gap-1">
        <input
          type="text"
          bind:value={pageInput}
          class="w-11 text-center rounded border border-slate-200 py-0.5 text-xs focus:border-indigo-500 focus:outline-none"
        />
        <span class="text-slate-400">/ {numPages || '-'}</span>
      </form>

      <button
        type="button"
        class="p-1.5 rounded hover:bg-slate-100 text-slate-600 disabled:opacity-40 cursor-pointer"
        disabled={page >= numPages}
        onclick={() => goToPage(page + 1)}
        title="下一页"
      >
        <ChevronRight class="w-4 h-4" />
      </button>
    </div>

    <div class="flex items-center gap-1">
      <span class="text-[10px] text-slate-400 mr-1 hidden sm:inline">MuPDF WASM</span>
      <button
        type="button"
        class="p-1.5 rounded hover:bg-slate-100 text-slate-600 cursor-pointer"
        title="缩小"
        onclick={() => (scale = Number(Math.max(0.5, scale - 0.15).toFixed(2)))}
      >
        <ZoomOut class="w-4 h-4" />
      </button>
      <span class="w-11 text-center text-slate-600 font-medium">{Math.round(scale * 100)}%</span>
      <button
        type="button"
        class="p-1.5 rounded hover:bg-slate-100 text-slate-600 cursor-pointer"
        title="放大"
        onclick={() => (scale = Number(Math.min(3, scale + 0.15).toFixed(2)))}
      >
        <ZoomIn class="w-4 h-4" />
      </button>
      <button
        type="button"
        class="p-1.5 rounded hover:bg-slate-100 text-slate-600 cursor-pointer"
        title="适应宽度"
        onclick={fitWidth}
      >
        <Maximize2 class="w-3.5 h-3.5" />
      </button>
    </div>
  </div>

  <!-- Body -->
  <div class="flex-1 flex overflow-hidden">
    {#if showOutline && outline.length > 0}
      <div class="w-56 shrink-0 bg-white border-r border-slate-200 overflow-y-auto p-2 text-xs space-y-1">
        <div class="px-2 py-1 font-semibold text-slate-500 uppercase text-[11px]">大纲</div>
        {#each outline as item}
          <button
            type="button"
            class="w-full text-left px-2 py-1 rounded hover:bg-slate-100 text-slate-700 truncate cursor-pointer disabled:opacity-50"
            title={item.title}
            disabled={item.page === null}
            onclick={() => item.page !== null && goToPage(item.page)}
          >
            {item.title}
          </button>
          {#if item.items?.length}
            {#each item.items as sub}
              <button
                type="button"
                class="w-full text-left pl-5 pr-2 py-1 rounded hover:bg-slate-100 text-slate-500 truncate cursor-pointer disabled:opacity-50"
                title={sub.title}
                disabled={sub.page === null}
                onclick={() => sub.page !== null && goToPage(sub.page)}
              >
                {sub.title}
              </button>
            {/each}
          {/if}
        {/each}
      </div>
    {/if}

    <div
      bind:this={scrollEl}
      onscroll={handleScroll}
      class="flex-1 overflow-auto px-5 py-5"
    >
      {#if loading}
        <div class="mt-20 text-center text-sm text-slate-500">正在加载 PDF（MuPDF WASM）...</div>
      {:else if error}
        <div class="mt-20 max-w-md mx-auto rounded-lg bg-red-50 border border-red-200 px-4 py-3 text-sm text-red-700">
          {error}
        </div>
      {:else}
        <div class="flex flex-col items-center">
          {#each pageSizes as size, idx (idx)}
            <div
              use:registerSlot={idx + 1}
              data-page={idx + 1}
              class="pdf-page-container shrink-0"
              style="width: {size.width * scale}px; height: {size.height * scale}px;"
            >
              <canvas use:registerCanvas={idx + 1} class="block"></canvas>
              <div
                class="textLayer"
                style="width: {size.width * scale}px; height: {size.height * scale}px;"
              >
                {#each textLinesByPage[idx + 1] ?? [] as line}
                  <span
                    style="left: {line.x}px; top: {line.y}px; width: {line.w}px; height: {line.h}px; font-size: {Math.max(8, line.h * 0.88)}px; line-height: {line.h}px;"
                  >{line.text}</span>
                {/each}
              </div>
            </div>
          {/each}
        </div>
      {/if}
    </div>
  </div>
</div>
