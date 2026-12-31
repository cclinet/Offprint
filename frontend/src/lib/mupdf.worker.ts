import type * as MuPdfNS from 'mupdf';

export interface OutlineNode {
  title: string;
  page: number | null; // 1-based page number
  items: OutlineNode[];
}

export interface PageSize {
  width: number;
  height: number;
}

export interface TextLineBox {
  text: string;
  x: number;
  y: number;
  w: number;
  h: number;
}

type WorkerRequest =
  | { id: number; type: 'load'; url: string }
  | { id: number; type: 'pageSize'; page: number }
  | { id: number; type: 'render'; page: number; scale: number; outputScale: number }
  | { id: number; type: 'close' };

let mupdfPromise: Promise<typeof MuPdfNS> | null = null;
function getMuPdf(): Promise<typeof MuPdfNS> {
  if (!mupdfPromise) {
    mupdfPromise = import('mupdf');
  }
  return mupdfPromise;
}

// Start preloading WASM immediately while keeping onmessage synchronously registered
void getMuPdf().catch(() => {});

let currentDoc: MuPdfNS.Document | null = null;

function convertOutline(
  doc: MuPdfNS.Document,
  items: ReturnType<MuPdfNS.Document['loadOutline']>
): OutlineNode[] {
  if (!items) return [];
  const result: OutlineNode[] = [];
  for (const item of items) {
    let pageNum: number | null = null;
    if (typeof item.page === 'number' && item.page >= 0) {
      pageNum = item.page + 1;
    } else if (item.uri) {
      try {
        const resolved = doc.resolveLink(item.uri);
        if (typeof resolved === 'number' && resolved >= 0) {
          pageNum = resolved + 1;
        }
      } catch {
        // ignore external or unresolvable link
      }
    }
    result.push({
      title: item.title || '(未命名章节)',
      page: pageNum,
      items: item.down ? convertOutline(doc, item.down) : [],
    });
  }
  return result;
}

interface MuPdfJsonText {
  blocks?: Array<{
    type?: string;
    lines?: Array<{
      bbox?: { x: number; y: number; w: number; h: number };
      text?: string;
    }>;
  }>;
}

function extractTextLines(page: MuPdfNS.Page, cssScale: number): TextLineBox[] {
  let stext: MuPdfNS.StructuredText | null = null;
  try {
    stext = page.toStructuredText('preserve-whitespace');
    const parsed = JSON.parse(stext.asJSON(cssScale)) as MuPdfJsonText;
    const lines: TextLineBox[] = [];
    for (const block of parsed.blocks ?? []) {
      if (block.type !== 'text' || !block.lines) continue;
      for (const line of block.lines) {
        if (!line.text || !line.bbox) continue;
        lines.push({
          text: line.text,
          x: line.bbox.x,
          y: line.bbox.y,
          w: line.bbox.w,
          h: line.bbox.h,
        });
      }
    }
    return lines;
  } catch {
    return [];
  } finally {
    stext?.destroy();
  }
}

self.onmessage = async (event: MessageEvent<WorkerRequest>) => {
  const msg = event.data;
  try {
    const mupdf = await getMuPdf();

    if (msg.type === 'close') {
      if (currentDoc) {
        currentDoc.destroy();
        currentDoc = null;
      }
      self.postMessage({ id: msg.id, type: 'closed' });
      return;
    }

    if (msg.type === 'load') {
      if (currentDoc) {
        currentDoc.destroy();
        currentDoc = null;
      }

      const resp = await fetch(msg.url);
      if (!resp.ok) {
        throw new Error(`HTTP ${resp.status} while loading PDF`);
      }
      const buf = await resp.arrayBuffer();
      const doc = mupdf.Document.openDocument(new Uint8Array(buf), 'application/pdf');
      currentDoc = doc;

      const numPages = doc.countPages();
      const ptToCss = 96 / 72;
      const pageSizes: PageSize[] = [];
      for (let i = 0; i < numPages; i++) {
        const p = doc.loadPage(i);
        try {
          const [x0, y0, x1, y1] = p.getBounds();
          pageSizes.push({
            width: (x1 - x0) * ptToCss,
            height: (y1 - y0) * ptToCss,
          });
        } finally {
          p.destroy();
        }
      }

      let outline: OutlineNode[] = [];
      try {
        outline = convertOutline(doc, doc.loadOutline());
      } catch {
        outline = [];
      }

      self.postMessage({
        id: msg.id,
        type: 'loaded',
        numPages,
        pageSizes,
        outline,
      });
      return;
    }

    if (!currentDoc) {
      throw new Error('No PDF document loaded');
    }

    if (msg.type === 'pageSize') {
      const page = currentDoc.loadPage(msg.page - 1);
      try {
        const [x0, y0, x1, y1] = page.getBounds();
        const ptToCss = 96 / 72;
        self.postMessage({
          id: msg.id,
          type: 'pageSize',
          width: (x1 - x0) * ptToCss,
          height: (y1 - y0) * ptToCss,
        });
      } finally {
        page.destroy();
      }
      return;
    }

    if (msg.type === 'render') {
      const page = currentDoc.loadPage(msg.page - 1);
      try {
        const [x0, y0, x1, y1] = page.getBounds();
        const cssScale = msg.scale * (96 / 72);
        const cssWidth = (x1 - x0) * cssScale;
        const cssHeight = (y1 - y0) * cssScale;
        const renderScale = cssScale * msg.outputScale;

        const pixmap = page.toPixmap(
          mupdf.Matrix.scale(renderScale, renderScale),
          mupdf.ColorSpace.DeviceRGB,
          true,
          true
        );

        let pixelCopy: Uint8ClampedArray;
        let width: number;
        let height: number;
        try {
          width = pixmap.getWidth();
          height = pixmap.getHeight();
          pixelCopy = new Uint8ClampedArray(pixmap.getPixels());
        } finally {
          pixmap.destroy();
        }

        const textLines = extractTextLines(page, cssScale);

        self.postMessage(
          {
            id: msg.id,
            type: 'rendered',
            width,
            height,
            cssWidth,
            cssHeight,
            pixels: pixelCopy.buffer,
            textLines,
          },
          { transfer: [pixelCopy.buffer] }
        );
      } finally {
        page.destroy();
      }
    }
  } catch (err) {
    self.postMessage({
      id: msg.id,
      type: 'error',
      message: err instanceof Error ? err.message : String(err),
    });
  }
};

// Notify main thread that message listener is ready
self.postMessage({ type: 'ready' });
