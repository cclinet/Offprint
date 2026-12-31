<script lang="ts">
  import {
    forceCenter,
    forceCollide,
    forceLink,
    forceManyBody,
    forceSimulation,
    type Simulation,
    type SimulationLinkDatum,
    type SimulationNodeDatum,
  } from 'd3-force';
  import { select } from 'd3-selection';
  import { zoom } from 'd3-zoom';
  import {
    ArrowLeftRight,
    ArrowRight,
    BookOpen,
    GitBranchPlus,
    Plus,
    RefreshCw,
    Save,
    Trash2,
    X,
  } from 'lucide-svelte';
  import { onDestroy, onMount } from 'svelte';
  import { api } from '../lib/api';
  import { store } from '../lib/stores.svelte';
  import { RELATION_TYPES, type GraphEdge, type GraphNode } from '../lib/types';

  interface SimNode extends SimulationNodeDatum {
    id: string;
    data: GraphNode;
    x: number;
    y: number;
  }

  interface SimLink extends SimulationLinkDatum<SimNode> {
    id: string;
    source: string | SimNode;
    target: string | SimNode;
    relation_type: string;
    note: string;
    bidirectional: boolean;
    curveOffset: number;
  }

  let svgEl = $state<SVGSVGElement | null>(null);
  let containerEl = $state<HTMLDivElement | null>(null);

  let nodes = $state<SimNode[]>([]);
  let links = $state<SimLink[]>([]);
  let transformStr = $state('translate(0,0) scale(1)');
  let hoveredId = $state<string | null>(null);
  let selectedNode = $state<GraphNode | null>(null);
  let selectedEdge = $state<{
    id: string;
    sourceId: string;
    targetId: string;
    relation_type: string;
    note: string;
    bidirectional: boolean;
  } | null>(null);

  // Connect mode & create edge modal state
  let connectMode = $state(false);
  let connectSourceId = $state<string | null>(null);
  let creatingEdge = $state(false);
  let newSourceId = $state('');
  let newTargetId = $state('');
  let newRelationType = $state('related');
  let newEdgeNote = $state('');
  let newEdgeBidirectional = $state(false);
  let savingEdge = $state(false);

  // Edit edge state
  let editEdgeSourceId = $state('');
  let editEdgeTargetId = $state('');
  let editEdgeType = $state('');
  let editEdgeNote = $state('');
  let editEdgeBidirectional = $state(false);
  let updatingEdge = $state(false);

  let filterFolderId = $state<string>('');
  let filterTagId = $state<string>('');
  let loading = $state(false);

  let simulation: Simulation<SimNode, SimLink> | null = null;
  let draggingNode: SimNode | null = null;
  let zoomBoundSvg: SVGSVGElement | null = null;

  onMount(() => {
    loadGraph();
  });

  onDestroy(() => {
    simulation?.stop();
  });

  $effect(() => {
    const el = svgEl;
    if (el && el !== zoomBoundSvg) {
      zoomBoundSvg = el;
      const zoomBehavior = zoom<SVGSVGElement, unknown>()
        .scaleExtent([0.25, 3])
        .on('zoom', (event) => {
          transformStr = event.transform.toString();
        });
      select(el).call(zoomBehavior);
    }
  });

  function paperTitleById(id: string): string {
    return (
      nodes.find((n) => n.id === id)?.data.title ??
      store.allPapers.find((p) => p.id === id)?.title ??
      id
    );
  }

  function assignCurveOffsets(edges: GraphEdge[]): number[] {
    // Group edges connecting the same unordered pair of nodes so parallel / bidirectional edges curve apart
    const groups = new Map<string, number[]>();
    edges.forEach((e, idx) => {
      const key = e.source < e.target ? `${e.source}|${e.target}` : `${e.target}|${e.source}`;
      const list = groups.get(key) ?? [];
      list.push(idx);
      groups.set(key, list);
    });

    const offsets = new Array<number>(edges.length).fill(0);
    for (const idxs of groups.values()) {
      if (idxs.length === 1) {
        offsets[idxs[0]] = 0;
        continue;
      }
      const step = 36;
      const mid = (idxs.length - 1) / 2;
      idxs.forEach((edgeIdx, pos) => {
        const raw = (pos - mid) * step;
        const e = edges[edgeIdx];
        // Flip sign if edge goes in opposite canonical direction so curves bow symmetrically apart
        offsets[edgeIdx] = e.source < e.target ? raw : -raw;
      });
    }
    return offsets;
  }

  function edgeGeometry(edge: SimLink): { path: string; labelX: number; labelY: number } {
    if (typeof edge.source === 'string' || typeof edge.target === 'string') {
      return { path: '', labelX: 0, labelY: 0 };
    }
    const x1 = edge.source.x;
    const y1 = edge.source.y;
    const x2 = edge.target.x;
    const y2 = edge.target.y;

    const dx = x2 - x1;
    const dy = y2 - y1;
    const dist = Math.hypot(dx, dy) || 1;
    const targetR = nodeRadius(edge.target.data) + 6;
    const sourceR = nodeRadius(edge.source.data) + (edge.bidirectional ? 6 : 2);

    const sx = x1 + (dx / dist) * sourceR;
    const sy = y1 + (dy / dist) * sourceR;
    const tx = x2 - (dx / dist) * targetR;
    const ty = y2 - (dy / dist) * targetR;

    const mx = (sx + tx) / 2;
    const my = (sy + ty) / 2;

    if (edge.curveOffset === 0) {
      return {
        path: `M ${sx} ${sy} L ${tx} ${ty}`,
        labelX: mx,
        labelY: my,
      };
    }

    const nx = -dy / dist;
    const ny = dx / dist;
    const cx = mx + nx * edge.curveOffset;
    const cy = my + ny * edge.curveOffset;
    // Midpoint of quadratic bezier at t = 0.5
    const lx = 0.25 * sx + 0.5 * cx + 0.25 * tx;
    const ly = 0.25 * sy + 0.5 * cy + 0.25 * ty;

    return {
      path: `M ${sx} ${sy} Q ${cx} ${cy} ${tx} ${ty}`,
      labelX: lx,
      labelY: ly,
    };
  }

  async function loadGraph() {
    loading = true;
    try {
      const data = await api.getGraph({
        folder_id: filterFolderId || null,
        tag_id: filterTagId || null,
      });

      const width = containerEl?.clientWidth || 900;
      const height = containerEl?.clientHeight || 600;
      const prevPos = new Map(nodes.map((n) => [n.id, { x: n.x, y: n.y }]));

      const simNodes: SimNode[] = data.nodes.map((n, idx) => {
        const prev = prevPos.get(n.id);
        return {
          id: n.id,
          data: n,
          x: prev ? prev.x : width / 2 + Math.cos(idx) * 140,
          y: prev ? prev.y : height / 2 + Math.sin(idx) * 140,
        };
      });

      const offsets = assignCurveOffsets(data.edges);
      const simLinks: SimLink[] = data.edges.map((e: GraphEdge, idx) => ({
        id: e.id,
        source: e.source,
        target: e.target,
        relation_type: e.relation_type,
        note: e.note,
        bidirectional: e.bidirectional,
        curveOffset: offsets[idx],
      }));

      simulation?.stop();
      simulation = forceSimulation<SimNode>(simNodes)
        .force(
          'link',
          forceLink<SimNode, SimLink>(simLinks)
            .id((d) => d.id)
            .distance(180)
        )
        .force('charge', forceManyBody().strength(-400))
        .force('center', forceCenter(width / 2, height / 2))
        .force('collide', forceCollide(48))
        .on('tick', () => {
          nodes = [...simNodes];
          links = [...simLinks];
        });

      nodes = simNodes;
      links = simLinks;

      if (selectedNode) {
        selectedNode = data.nodes.find((n) => n.id === selectedNode?.id) ?? null;
      }
      if (selectedEdge) {
        const refreshed = data.edges.find((e) => e.id === selectedEdge?.id);
        if (!refreshed) {
          selectedEdge = null;
        } else {
          selectedEdge = {
            id: refreshed.id,
            sourceId: refreshed.source,
            targetId: refreshed.target,
            relation_type: refreshed.relation_type,
            note: refreshed.note,
            bidirectional: refreshed.bidirectional,
          };
          editEdgeSourceId = refreshed.source;
          editEdgeTargetId = refreshed.target;
          editEdgeType = refreshed.relation_type;
          editEdgeNote = refreshed.note;
          editEdgeBidirectional = refreshed.bidirectional;
        }
      }
    } catch (err) {
      store.notify(err instanceof Error ? err.message : '加载图谱失败', 'error');
    } finally {
      loading = false;
    }
  }

  function nodeColor(n: GraphNode): string {
    if (n.tags.length > 0) return n.tags[0].color;
    return '#6366f1';
  }

  function nodeRadius(n: GraphNode): number {
    return Math.min(26, 12 + n.link_count * 2.5);
  }

  function isNeighbor(id: string): boolean {
    if (!hoveredId) return true;
    if (id === hoveredId) return true;
    return links.some((l) => {
      const s = typeof l.source === 'string' ? l.source : l.source.id;
      const t = typeof l.target === 'string' ? l.target : l.target.id;
      return (s === hoveredId && t === id) || (t === hoveredId && s === id);
    });
  }

  function isEdgeHighlighted(l: SimLink): boolean {
    if (selectedEdge?.id === l.id) return true;
    if (!hoveredId) return true;
    const s = typeof l.source === 'string' ? l.source : l.source.id;
    const t = typeof l.target === 'string' ? l.target : l.target.id;
    return s === hoveredId || t === hoveredId;
  }

  function openCreateEdgeModal(srcId = '', dstId = '') {
    newSourceId = srcId;
    newTargetId = dstId;
    newRelationType = 'related';
    newEdgeNote = '';
    newEdgeBidirectional = false;
    creatingEdge = true;
  }

  function toggleConnectMode() {
    connectMode = !connectMode;
    connectSourceId = null;
    if (connectMode) {
      selectedEdge = null;
      selectedNode = null;
    }
  }

  function handleNodeClick(e: MouseEvent, node: SimNode) {
    e.stopPropagation();
    if (connectMode) {
      if (!connectSourceId) {
        connectSourceId = node.id;
      } else if (connectSourceId === node.id) {
        connectSourceId = null;
      } else {
        const src = connectSourceId;
        connectSourceId = null;
        openCreateEdgeModal(src, node.id);
      }
      return;
    }
    selectedEdge = null;
    selectedNode = node.data;
  }

  function handleEdgeClick(e: MouseEvent, edge: SimLink) {
    e.stopPropagation();
    const sourceId = typeof edge.source === 'string' ? edge.source : edge.source.id;
    const targetId = typeof edge.target === 'string' ? edge.target : edge.target.id;
    selectedNode = null;
    selectedEdge = {
      id: edge.id,
      sourceId,
      targetId,
      relation_type: edge.relation_type,
      note: edge.note,
      bidirectional: edge.bidirectional,
    };
    editEdgeSourceId = sourceId;
    editEdgeTargetId = targetId;
    editEdgeType = edge.relation_type;
    editEdgeNote = edge.note;
    editEdgeBidirectional = edge.bidirectional;
  }

  async function handleCreateEdge(e: SubmitEvent) {
    e.preventDefault();
    if (!newSourceId || !newTargetId) return;
    if (newSourceId === newTargetId) {
      store.notify('起点和终点不能是同一篇论文', 'error');
      return;
    }
    savingEdge = true;
    try {
      await api.createLink({
        source_paper_id: newSourceId,
        target_paper_id: newTargetId,
        relation_type: newRelationType.trim() || 'related',
        note: newEdgeNote.trim(),
        bidirectional: newEdgeBidirectional,
      });
      creatingEdge = false;
      connectMode = false;
      connectSourceId = null;
      await Promise.all([loadGraph(), store.refreshAll()]);
      store.notify('已添加关系边', 'success');
    } catch (err) {
      store.notify(err instanceof Error ? err.message : '添加边失败', 'error');
    } finally {
      savingEdge = false;
    }
  }

  async function handleUpdateEdge(e: SubmitEvent) {
    e.preventDefault();
    if (!selectedEdge) return;
    updatingEdge = true;
    try {
      await api.updateLink(selectedEdge.id, {
        source_paper_id: editEdgeSourceId,
        target_paper_id: editEdgeTargetId,
        relation_type: editEdgeType.trim() || 'related',
        note: editEdgeNote.trim(),
        bidirectional: editEdgeBidirectional,
      });
      await Promise.all([loadGraph(), store.refreshAll()]);
      store.notify('已保存边属性', 'success');
    } catch (err) {
      store.notify(err instanceof Error ? err.message : '保存失败', 'error');
    } finally {
      updatingEdge = false;
    }
  }

  async function handleDeleteEdge() {
    if (!selectedEdge) return;
    if (!window.confirm('确定删除这条关系边？')) return;
    try {
      await api.deleteLink(selectedEdge.id);
      selectedEdge = null;
      await Promise.all([loadGraph(), store.refreshAll()]);
      store.notify('关系边已删除', 'success');
    } catch (err) {
      store.notify(err instanceof Error ? err.message : '删除失败', 'error');
    }
  }

  function onNodeMouseDown(e: MouseEvent, node: SimNode) {
    e.stopPropagation();
    if (connectMode) return;
    draggingNode = node;
    node.fx = node.x;
    node.fy = node.y;
    simulation?.alphaTarget(0.3).restart();

    const startX = e.clientX;
    const startY = e.clientY;
    const origX = node.x;
    const origY = node.y;

    const onMove = (ev: MouseEvent) => {
      if (!draggingNode) return;
      draggingNode.fx = origX + (ev.clientX - startX);
      draggingNode.fy = origY + (ev.clientY - startY);
    };
    const onUp = () => {
      if (draggingNode) {
        draggingNode.fx = null;
        draggingNode.fy = null;
        draggingNode = null;
      }
      simulation?.alphaTarget(0);
      window.removeEventListener('mousemove', onMove);
      window.removeEventListener('mouseup', onUp);
    };
    window.addEventListener('mousemove', onMove);
    window.addEventListener('mouseup', onUp);
  }
</script>

<div class="flex-1 flex flex-col h-full overflow-hidden bg-slate-50">
  <!-- Graph toolbar -->
  <div class="h-11 shrink-0 bg-white border-b border-slate-200 px-4 flex items-center justify-between gap-3 text-xs">
    <div class="flex items-center gap-2">
      <select
        bind:value={filterFolderId}
        onchange={loadGraph}
        class="rounded-md border border-slate-200 bg-white px-2.5 py-1 text-xs focus:border-indigo-500 focus:outline-none"
      >
        <option value="">全部目录</option>
        {#each store.folders as f (f.id)}
          <option value={f.id}>/{f.rel_path}</option>
        {/each}
      </select>

      <select
        bind:value={filterTagId}
        onchange={loadGraph}
        class="rounded-md border border-slate-200 bg-white px-2.5 py-1 text-xs focus:border-indigo-500 focus:outline-none"
      >
        <option value="">全部标签</option>
        {#each store.tags as t (t.id)}
          <option value={t.id}>{t.name}</option>
        {/each}
      </select>

      <span class="text-slate-200">|</span>

      <button
        type="button"
        class="inline-flex items-center gap-1.5 rounded-md px-2.5 py-1 font-medium transition-colors cursor-pointer {connectMode
          ? 'bg-indigo-600 text-white'
          : 'border border-slate-200 text-slate-700 hover:bg-slate-50'}"
        onclick={toggleConnectMode}
        title="点击起点节点再点击终点节点快速连线"
      >
        <GitBranchPlus class="w-3.5 h-3.5" />
        <span>{connectMode ? '退出连线模式' : '连线模式'}</span>
      </button>

      <button
        type="button"
        class="inline-flex items-center gap-1 rounded-md border border-slate-200 px-2.5 py-1 text-slate-700 hover:bg-slate-50 cursor-pointer"
        onclick={() => openCreateEdgeModal()}
      >
        <Plus class="w-3.5 h-3.5" />
        <span>添加边</span>
      </button>

      <button
        type="button"
        class="inline-flex items-center gap-1 rounded-md border border-slate-200 px-2 py-1 text-slate-600 hover:bg-slate-50 cursor-pointer"
        onclick={loadGraph}
        title="刷新图谱"
      >
        <RefreshCw class="w-3.5 h-3.5 {loading ? 'animate-spin' : ''}" />
      </button>
    </div>

    <div class="text-slate-400">
      {#if connectMode}
        <span class="text-indigo-600 font-medium">
          {connectSourceId
            ? `已选起点「${paperTitleById(connectSourceId)}」，请点击终点节点`
            : '连线模式：请先点击起点论文节点'}
        </span>
      {:else}
        {nodes.length} 篇论文 · {links.length} 条边（点击边可编辑属性）
      {/if}
    </div>
  </div>

  <!-- Canvas -->
  <div bind:this={containerEl} class="flex-1 relative overflow-hidden">
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <svg
      bind:this={svgEl}
      class="w-full h-full {connectMode ? 'cursor-crosshair' : 'cursor-grab active:cursor-grabbing'}"
      onclick={() => {
        selectedNode = null;
        selectedEdge = null;
      }}
    >
      <defs>
        <marker
          id="arrow"
          viewBox="0 -5 10 10"
          refX="8"
          refY="0"
          markerWidth="6"
          markerHeight="6"
          orient="auto"
        >
          <path d="M0,-5L10,0L0,5" fill="#94a3b8" />
        </marker>
        <marker
          id="arrow-selected"
          viewBox="0 -5 10 10"
          refX="8"
          refY="0"
          markerWidth="6"
          markerHeight="6"
          orient="auto"
        >
          <path d="M0,-5L10,0L0,5" fill="#4f46e5" />
        </marker>
        <marker
          id="arrow-start"
          viewBox="0 -5 10 10"
          refX="2"
          refY="0"
          markerWidth="6"
          markerHeight="6"
          orient="auto"
        >
          <path d="M10,-5L0,0L10,5" fill="#94a3b8" />
        </marker>
        <marker
          id="arrow-start-selected"
          viewBox="0 -5 10 10"
          refX="2"
          refY="0"
          markerWidth="6"
          markerHeight="6"
          orient="auto"
        >
          <path d="M10,-5L0,0L10,5" fill="#4f46e5" />
        </marker>
      </defs>

      <g transform={transformStr}>
        <!-- Edges -->
        {#each links as edge (edge.id)}
          {#if typeof edge.source !== 'string' && typeof edge.target !== 'string'}
            <!-- svelte-ignore a11y_click_events_have_key_events -->
            <!-- svelte-ignore a11y_no_static_element_interactions -->
            <g
              opacity={isEdgeHighlighted(edge) ? 1 : 0.15}
              class="cursor-pointer"
              onmousedown={(e) => e.stopPropagation()}
              onclick={(e) => handleEdgeClick(e, edge)}
            >
              <!-- Wide invisible hit target for easy clicking -->
              <path
                d={edgeGeometry(edge).path}
                fill="none"
                stroke="transparent"
                stroke-width="16"
              />
              <path
                d={edgeGeometry(edge).path}
                fill="none"
                stroke={selectedEdge?.id === edge.id ? '#4f46e5' : '#94a3b8'}
                stroke-width={selectedEdge?.id === edge.id ? 2.5 : 1.6}
                marker-start={edge.bidirectional
                  ? selectedEdge?.id === edge.id
                    ? 'url(#arrow-start-selected)'
                    : 'url(#arrow-start)'
                  : undefined}
                marker-end={selectedEdge?.id === edge.id ? 'url(#arrow-selected)' : 'url(#arrow)'}
              />
              <text
                x={edgeGeometry(edge).labelX}
                y={edgeGeometry(edge).labelY - 5}
                text-anchor="middle"
                class="text-[10px] font-medium select-none {selectedEdge?.id === edge.id ? 'fill-indigo-700' : 'fill-slate-600'}"
              >
                {edge.relation_type}
              </text>
              {#if edge.note}
                <text
                  x={edgeGeometry(edge).labelX}
                  y={edgeGeometry(edge).labelY + 9}
                  text-anchor="middle"
                  class="text-[9px] fill-slate-400 select-none"
                >
                  {edge.note.length > 20 ? `${edge.note.slice(0, 20)}…` : edge.note}
                </text>
              {/if}
            </g>
          {/if}
        {/each}

        <!-- Nodes -->
        {#each nodes as node (node.id)}
          <!-- svelte-ignore a11y_click_events_have_key_events -->
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <g
            transform="translate({node.x}, {node.y})"
            opacity={isNeighbor(node.id) ? 1 : 0.2}
            class="cursor-pointer"
            onmouseenter={() => (hoveredId = node.id)}
            onmouseleave={() => (hoveredId = null)}
            onmousedown={(e) => onNodeMouseDown(e, node)}
            onclick={(e) => handleNodeClick(e, node)}
          >
            <circle
              r={nodeRadius(node.data)}
              fill={nodeColor(node.data)}
              stroke={connectSourceId === node.id
                ? '#f59e0b'
                : selectedNode?.id === node.id
                  ? '#0f172a'
                  : '#ffffff'}
              stroke-width={connectSourceId === node.id || selectedNode?.id === node.id ? 3.5 : 2}
            />
            <text
              y={nodeRadius(node.data) + 14}
              text-anchor="middle"
              class="text-[11px] font-medium fill-slate-700 select-none pointer-events-none"
            >
              {node.data.title.length > 26 ? `${node.data.title.slice(0, 26)}…` : node.data.title}
            </text>
          </g>
        {/each}
      </g>
    </svg>

    {#if nodes.length === 0 && !loading}
      <div class="pointer-events-none absolute inset-0 flex items-center justify-center text-sm text-slate-400">
        当前条件下暂无论文节点
      </div>
    {/if}

    <!-- Selected node drawer -->
    {#if selectedNode}
      <div class="absolute top-4 right-4 w-72 rounded-xl bg-white shadow-lg border border-slate-200 p-4 space-y-3">
        <div class="flex items-start justify-between gap-2">
          <h3 class="text-sm font-semibold text-slate-900 leading-snug">{selectedNode.title}</h3>
          <button
            type="button"
            class="p-0.5 text-slate-400 hover:text-slate-600 cursor-pointer"
            onclick={() => (selectedNode = null)}
          >
            <X class="w-4 h-4" />
          </button>
        </div>

        {#if selectedNode.authors}
          <p class="text-xs text-slate-500">{selectedNode.authors}</p>
        {/if}

        <div class="flex flex-wrap gap-1">
          {#each selectedNode.tags as tag (tag.id)}
            <span
              class="rounded-full px-2 py-0.5 text-[11px] text-white"
              style="background-color: {tag.color}"
            >
              {tag.name}
            </span>
          {/each}
        </div>

        <div class="text-xs text-slate-400">
          关联数量：{selectedNode.link_count}
        </div>

        <div class="flex gap-2">
          <button
            type="button"
            class="flex-1 inline-flex items-center justify-center gap-1.5 rounded-lg bg-indigo-600 px-3 py-2 text-xs font-medium text-white hover:bg-indigo-700 cursor-pointer"
            onclick={() => selectedNode && store.openReader(selectedNode.id)}
          >
            <BookOpen class="w-3.5 h-3.5" />
            打开阅读
          </button>
          <button
            type="button"
            class="inline-flex items-center justify-center gap-1 rounded-lg border border-slate-200 px-3 py-2 text-xs font-medium text-slate-700 hover:bg-slate-50 cursor-pointer"
            onclick={() => selectedNode && openCreateEdgeModal(selectedNode.id)}
          >
            <GitBranchPlus class="w-3.5 h-3.5" />
            连线
          </button>
        </div>
      </div>
    {/if}

    <!-- Selected edge editor drawer -->
    {#if selectedEdge}
      <form
        onsubmit={handleUpdateEdge}
        class="absolute top-4 right-4 w-80 rounded-xl bg-white shadow-lg border border-slate-200 p-4 space-y-3"
      >
        <div class="flex items-center justify-between">
          <h3 class="text-sm font-semibold text-slate-900">编辑关系边</h3>
          <button
            type="button"
            class="p-0.5 text-slate-400 hover:text-slate-600 cursor-pointer"
            onclick={() => (selectedEdge = null)}
          >
            <X class="w-4 h-4" />
          </button>
        </div>

        <div class="rounded-lg bg-slate-50 border border-slate-100 p-2.5 text-xs space-y-1">
          <div class="font-medium text-slate-700 truncate">{paperTitleById(editEdgeSourceId)}</div>
          <div class="flex items-center justify-between gap-2">
            <div class="flex items-center gap-1 text-indigo-600 text-[11px]">
              {#if editEdgeBidirectional}
                <ArrowLeftRight class="w-3.5 h-3.5" />
              {:else}
                <ArrowRight class="w-3.5 h-3.5" />
              {/if}
              <span>{editEdgeType || 'related'}</span>
            </div>
            <div class="flex items-center gap-2">
              <label class="inline-flex items-center gap-1 text-[11px] text-slate-600 cursor-pointer">
                <input type="checkbox" bind:checked={editEdgeBidirectional} class="accent-indigo-600" />
                双向
              </label>
              {#if !editEdgeBidirectional}
                <button
                  type="button"
                  class="inline-flex items-center gap-1 rounded border border-slate-200 bg-white px-1.5 py-0.5 text-[10px] text-slate-600 hover:bg-slate-100 cursor-pointer"
                  onclick={() => {
                    const tmp = editEdgeSourceId;
                    editEdgeSourceId = editEdgeTargetId;
                    editEdgeTargetId = tmp;
                  }}
                >
                  <ArrowLeftRight class="w-3 h-3" />
                  反转
                </button>
              {/if}
            </div>
          </div>
          <div class="font-medium text-slate-700 truncate">{paperTitleById(editEdgeTargetId)}</div>
        </div>

        <div>
          <label class="block text-xs font-medium text-slate-600 mb-1" for="edit-edge-type">
            关系类型
          </label>
          <select
            id="edit-edge-type"
            bind:value={editEdgeType}
            class="w-full rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 text-xs focus:border-indigo-500 focus:outline-none"
          >
            {#each RELATION_TYPES as rt}
              <option value={rt.value}>{rt.label}</option>
            {/each}
            {#if editEdgeType && !RELATION_TYPES.some((rt) => rt.value === editEdgeType)}
              <option value={editEdgeType}>{editEdgeType}</option>
            {/if}
          </select>
        </div>

        <div>
          <label class="block text-xs font-medium text-slate-600 mb-1" for="edit-edge-note">
            边属性 / 关系说明
          </label>
          <textarea
            id="edit-edge-note"
            rows="3"
            bind:value={editEdgeNote}
            placeholder="例如：在方法上改进了注意力复杂度，实验提升 2.3%..."
            class="w-full rounded-lg border border-slate-300 px-2.5 py-1.5 text-xs focus:border-indigo-500 focus:outline-none resize-none"
          ></textarea>
        </div>

        <div class="flex items-center justify-between pt-1">
          <button
            type="button"
            class="inline-flex items-center gap-1 rounded-lg px-2.5 py-1.5 text-xs text-red-600 hover:bg-red-50 cursor-pointer"
            onclick={handleDeleteEdge}
          >
            <Trash2 class="w-3.5 h-3.5" />
            删除边
          </button>
          <button
            type="submit"
            disabled={updatingEdge}
            class="inline-flex items-center gap-1 rounded-lg bg-indigo-600 px-3 py-1.5 text-xs font-medium text-white hover:bg-indigo-700 disabled:opacity-50 cursor-pointer"
          >
            <Save class="w-3.5 h-3.5" />
            {updatingEdge ? '保存中...' : '保存属性'}
          </button>
        </div>
      </form>
    {/if}
  </div>
</div>

<!-- Create edge modal -->
{#if creatingEdge}
  <div class="fixed inset-0 z-50 flex items-center justify-center bg-slate-900/40 p-4">
    <form
      onsubmit={handleCreateEdge}
      class="w-full max-w-md rounded-xl bg-white p-5 shadow-xl border border-slate-200 space-y-4"
    >
      <div class="flex items-center justify-between">
        <h3 class="text-sm font-semibold text-slate-800">添加论文关系边</h3>
        <button
          type="button"
          class="p-1 text-slate-400 hover:text-slate-600 cursor-pointer"
          onclick={() => (creatingEdge = false)}
        >
          <X class="w-4 h-4" />
        </button>
      </div>

      <div class="space-y-3">
        <div>
          <label class="block text-xs font-medium text-slate-600 mb-1" for="new-edge-src">
            起点论文
          </label>
          <select
            id="new-edge-src"
            bind:value={newSourceId}
            required
            class="w-full rounded-lg border border-slate-300 bg-white px-3 py-2 text-xs focus:border-indigo-500 focus:outline-none"
          >
            <option value="">选择起点论文...</option>
            {#each store.allPapers as p (p.id)}
              <option value={p.id}>{p.title}</option>
            {/each}
          </select>
        </div>

        <div>
          <label class="block text-xs font-medium text-slate-600 mb-1" for="new-edge-dst">
            终点论文
          </label>
          <select
            id="new-edge-dst"
            bind:value={newTargetId}
            required
            class="w-full rounded-lg border border-slate-300 bg-white px-3 py-2 text-xs focus:border-indigo-500 focus:outline-none"
          >
            <option value="">选择终点论文...</option>
            {#each store.allPapers as p (p.id)}
              <option value={p.id}>{p.title}</option>
            {/each}
          </select>
        </div>

        <div>
          <label class="block text-xs font-medium text-slate-600 mb-1" for="new-edge-type">
            关系类型
          </label>
          <select
            id="new-edge-type"
            bind:value={newRelationType}
            class="w-full rounded-lg border border-slate-300 bg-white px-3 py-2 text-xs focus:border-indigo-500 focus:outline-none"
          >
            {#each RELATION_TYPES as rt}
              <option value={rt.value}>{rt.label}</option>
            {/each}
          </select>
        </div>

        <label class="inline-flex items-center gap-2 text-xs text-slate-700 cursor-pointer">
          <input type="checkbox" bind:checked={newEdgeBidirectional} class="accent-indigo-600" />
          <span>设为双向关系（↔）</span>
        </label>

        <div>
          <label class="block text-xs font-medium text-slate-600 mb-1" for="new-edge-note">
            边属性 / 关系说明
          </label>
          <textarea
            id="new-edge-note"
            rows="3"
            bind:value={newEdgeNote}
            placeholder="写下两篇论文之间的具体联系、对比或属性说明..."
            class="w-full rounded-lg border border-slate-300 px-3 py-2 text-xs focus:border-indigo-500 focus:outline-none resize-none"
          ></textarea>
        </div>
      </div>

      <div class="flex justify-end gap-2 pt-1">
        <button
          type="button"
          class="rounded-lg border border-slate-200 px-3 py-1.5 text-xs text-slate-600 hover:bg-slate-50 cursor-pointer"
          onclick={() => (creatingEdge = false)}
        >
          取消
        </button>
        <button
          type="submit"
          disabled={savingEdge}
          class="rounded-lg bg-indigo-600 px-3.5 py-1.5 text-xs font-medium text-white hover:bg-indigo-700 disabled:opacity-50 cursor-pointer"
        >
          {savingEdge ? '添加中...' : '创建边'}
        </button>
      </div>
    </form>
  </div>
{/if}
