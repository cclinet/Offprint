<p align="center">
  <img src="frontend/public/logo.svg" width="72" height="72" alt="Offprint Logo" />
</p>

<h1 align="center">Offprint</h1>

<p align="center">
  A local-first academic paper manager and reader built with <strong>Rust (Axum + SQLite)</strong> and <strong>Svelte 5 (MuPDF WASM)</strong>.
</p>

---

## Features

- **Flexible Paper Import**: Download papers directly from PDF or arXiv links, or upload local PDFs via drag-and-drop.
- **Real-Filesystem Vault**: Organize papers in nested folders mapped 1:1 to real directories on disk, backed by SQLite metadata, with drag-and-drop organization, custom sorting, and vault sync.
- **Crisp In-Browser PDF Reader**: Powered by **MuPDF.js (WASM)** in a dedicated Web Worker with continuous scroll, HiDPI supersampling, outline navigation, selectable text layer, and automatic reading progress persistence.
- **Side-by-Side Markdown Notes**: Stored alongside each paper (`<name>.md`), with collapsible split-view editing, KaTeX math rendering, auto-save, and clickable `[p.N](#page=N)` page-jump links.
- **Tags & Interactive Relation Graph**: Color-coded multi-tag filtering and an interactive `d3-force` graph supporting directed and bidirectional (`↔`) paper links with editable edge notes.

## Storage Layout

```text
library/
├── .offprint/offprint.db       # SQLite metadata (WAL mode)
└── ML/Transformers/
    ├── attention.pdf
    └── attention.md            # Sidecar Markdown notes
```

## Quick Start

Requires **Rust** (stable) and **Node.js** (v20+). Run from the repository root:

```bash
# Build frontend assets
npm --prefix frontend install
npm --prefix frontend run build

# Build and start the server (serves both /api and the SPA)
cargo run --release --manifest-path backend/Cargo.toml
```

Open `http://127.0.0.1:3000` in your browser.

For development with hot reload, run the backend and Vite dev server in separate terminals:

```bash
cargo run --manifest-path backend/Cargo.toml
npm --prefix frontend run dev
```

## Configuration

| Variable | Default | Description |
| :--- | :--- | :--- |
| `OFFPRINT_LIBRARY_DIR` | `./library` | Root directory of the paper vault |
| `OFFPRINT_HOST` | `127.0.0.1` | Server bind address |
| `OFFPRINT_PORT` | `3000` | Server listen port |
| `OFFPRINT_STATIC_DIR` | `./frontend/dist` | Directory containing built frontend assets |
| `OFFPRINT_API_TARGET` | `http://$OFFPRINT_HOST:$OFFPRINT_PORT` | Vite dev server `/api` proxy target |

## License

Licensed under the [GNU Affero General Public License v3.0](LICENSE) (AGPL-3.0-or-later).
