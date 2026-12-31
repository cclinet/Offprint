<script lang="ts">
  import { BookOpen, Library, Network } from 'lucide-svelte';
  import { onMount } from 'svelte';
  import GraphView from './components/GraphView.svelte';
  import ImportModal from './components/ImportModal.svelte';
  import PaperList from './components/PaperList.svelte';
  import ReaderView from './components/ReaderView.svelte';
  import Sidebar from './components/Sidebar.svelte';
  import { store } from './lib/stores.svelte';

  let importModalOpen = $state(false);

  onMount(() => {
    store.refreshAll();
  });
</script>

<div class="h-screen w-screen flex flex-col overflow-hidden bg-slate-50">
  <!-- Top navigation -->
  <header class="h-12 shrink-0 bg-white border-b border-slate-200 px-4 flex items-center justify-between">
    <div class="flex items-center gap-6">
      <div class="flex items-center gap-2 font-bold text-slate-900 tracking-tight">
        <img src="/logo.svg" alt="Offprint" class="h-7 w-7 rounded-md shrink-0" />
        <span>Offprint</span>
      </div>

      <nav class="flex items-center gap-1">
        <button
          type="button"
          class="inline-flex items-center gap-1.5 rounded-md px-3 py-1.5 text-xs font-medium transition-colors cursor-pointer {store.view === 'library'
            ? 'bg-indigo-50 text-indigo-700'
            : 'text-slate-600 hover:bg-slate-100'}"
          onclick={() => (store.view = 'library')}
        >
          <Library class="w-3.5 h-3.5" />
          文献库
        </button>
        <button
          type="button"
          class="inline-flex items-center gap-1.5 rounded-md px-3 py-1.5 text-xs font-medium transition-colors cursor-pointer disabled:opacity-40 {store.view === 'reader'
            ? 'bg-indigo-50 text-indigo-700'
            : 'text-slate-600 hover:bg-slate-100'}"
          disabled={!store.activePaperId}
          onclick={() => (store.view = 'reader')}
        >
          <BookOpen class="w-3.5 h-3.5" />
          阅读器
        </button>
        <button
          type="button"
          class="inline-flex items-center gap-1.5 rounded-md px-3 py-1.5 text-xs font-medium transition-colors cursor-pointer {store.view === 'graph'
            ? 'bg-indigo-50 text-indigo-700'
            : 'text-slate-600 hover:bg-slate-100'}"
          onclick={() => (store.view = 'graph')}
        >
          <Network class="w-3.5 h-3.5" />
          关系图谱
        </button>
      </nav>
    </div>

    <div class="text-xs text-slate-400">
      Local Vault · SQLite
    </div>
  </header>

  <!-- Main workspace -->
  <div class="flex-1 flex overflow-hidden">
    {#if store.view === 'library'}
      <Sidebar onOpenImport={() => (importModalOpen = true)} />
      <PaperList />
    {:else if store.view === 'reader' && store.activePaperId}
      <ReaderView paperId={store.activePaperId} />
    {:else if store.view === 'graph'}
      <GraphView />
    {/if}
  </div>
</div>

<ImportModal open={importModalOpen} onClose={() => (importModalOpen = false)} />

{#if store.toast}
  <div
    class="fixed bottom-4 right-4 z-50 rounded-lg px-4 py-2.5 text-sm shadow-lg border transition-all {store.toast.type === 'error'
      ? 'bg-red-600 text-white border-red-700'
      : store.toast.type === 'success'
        ? 'bg-emerald-600 text-white border-emerald-700'
        : 'bg-slate-800 text-white border-slate-900'}"
  >
    {store.toast.message}
  </div>
{/if}
