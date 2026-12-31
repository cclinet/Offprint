<script lang="ts">
  import {
    ChevronDown,
    ChevronRight,
    Folder as FolderIcon,
    FolderOpen,
    FolderPlus,
    Pencil,
    Trash2,
  } from 'lucide-svelte';
  import type { FolderNode } from '../lib/types';
  import FolderTreeItem from './FolderTreeItem.svelte';

  interface Props {
    node: FolderNode;
    depth?: number;
    selectedFolderId: string | null;
    onSelect: (id: string) => void;
    onCreateChild: (parentId: string) => void;
    onRename: (node: FolderNode) => void;
    onDelete: (node: FolderNode) => void;
    onDropPaper: (paperId: string, folderId: string) => void;
    onDropFolder: (draggedFolderId: string, targetFolderId: string) => void;
  }

  let {
    node,
    depth = 0,
    selectedFolderId,
    onSelect,
    onCreateChild,
    onRename,
    onDelete,
    onDropPaper,
    onDropFolder,
  }: Props = $props();

  let expanded = $state(true);
  let dragOver = $state(false);
  let isSelected = $derived(selectedFolderId === node.id);

  function handleDragStart(e: DragEvent) {
    e.stopPropagation();
    if (e.dataTransfer) {
      e.dataTransfer.effectAllowed = 'move';
      e.dataTransfer.setData('application/x-offprint-folder-id', node.id);
    }
  }

  function handleDragOver(e: DragEvent) {
    e.preventDefault();
    if (e.dataTransfer) {
      e.dataTransfer.dropEffect = 'move';
    }
    dragOver = true;
  }

  function handleDragLeave() {
    dragOver = false;
  }

  function handleDrop(e: DragEvent) {
    e.preventDefault();
    e.stopPropagation();
    dragOver = false;
    const draggedFolderId = e.dataTransfer?.getData('application/x-offprint-folder-id');
    if (draggedFolderId) {
      if (draggedFolderId !== node.id) {
        onDropFolder(draggedFolderId, node.id);
      }
      return;
    }
    const paperId =
      e.dataTransfer?.getData('application/x-offprint-paper-id') ||
      e.dataTransfer?.getData('text/plain');
    if (paperId) {
      onDropPaper(paperId, node.id);
    }
  }
</script>

<div>
  <div
    draggable="true"
    ondragstart={handleDragStart}
    class="group flex items-center gap-1 rounded-md px-2 py-1.5 text-sm cursor-pointer transition-colors {dragOver
      ? 'bg-indigo-100 text-indigo-800 ring-2 ring-indigo-400 font-medium'
      : isSelected
        ? 'bg-indigo-50 text-indigo-700 font-medium'
        : 'text-slate-700 hover:bg-slate-100'}"
    style="padding-left: {depth * 14 + 8}px"
    role="button"
    tabindex="0"
    ondragover={handleDragOver}
    ondragleave={handleDragLeave}
    ondrop={handleDrop}
    onclick={() => onSelect(node.id)}
    onkeydown={(e) => e.key === 'Enter' && onSelect(node.id)}
  >
    <button
      type="button"
      class="p-0.5 text-slate-400 hover:text-slate-600 shrink-0"
      onclick={(e) => {
        e.stopPropagation();
        expanded = !expanded;
      }}
      aria-label="Toggle folder"
    >
      {#if node.children.length > 0}
        {#if expanded}
          <ChevronDown class="w-3.5 h-3.5" />
        {:else}
          <ChevronRight class="w-3.5 h-3.5" />
        {/if}
      {:else}
        <span class="inline-block w-3.5"></span>
      {/if}
    </button>

    {#if isSelected}
      <FolderOpen class="w-4 h-4 text-indigo-500 shrink-0" />
    {:else}
      <FolderIcon class="w-4 h-4 text-slate-400 shrink-0" />
    {/if}

    <span class="truncate flex-1" title={node.rel_path}>{node.name}</span>

    {#if node.paper_count > 0}
      <span class="text-xs text-slate-400 group-hover:hidden">{node.paper_count}</span>
    {/if}

    <div class="hidden group-hover:flex items-center gap-0.5 shrink-0">
      <button
        type="button"
        class="p-1 rounded hover:bg-slate-200 text-slate-500"
        title="新建子目录"
        onclick={(e) => {
          e.stopPropagation();
          onCreateChild(node.id);
        }}
      >
        <FolderPlus class="w-3.5 h-3.5" />
      </button>
      <button
        type="button"
        class="p-1 rounded hover:bg-slate-200 text-slate-500"
        title="重命名目录"
        onclick={(e) => {
          e.stopPropagation();
          onRename(node);
        }}
      >
        <Pencil class="w-3.5 h-3.5" />
      </button>
      <span class="mx-1 h-3 w-px bg-slate-200" aria-hidden="true"></span>
      <button
        type="button"
        class="p-1 rounded hover:bg-red-100 text-slate-500 hover:text-red-600"
        title="删除目录"
        onclick={(e) => {
          e.stopPropagation();
          onDelete(node);
        }}
      >
        <Trash2 class="w-3.5 h-3.5" />
      </button>
    </div>
  </div>

  {#if expanded && node.children.length > 0}
    {#each node.children as child (child.id)}
      <FolderTreeItem
        node={child}
        depth={depth + 1}
        {selectedFolderId}
        {onSelect}
        {onCreateChild}
        {onRename}
        {onDelete}
        {onDropPaper}
        {onDropFolder}
      />
    {/each}
  {/if}
</div>
