pub mod config;
pub mod db;
pub mod error;
pub mod models;
pub mod routes;
pub mod services;

use std::path::PathBuf;

use axum::extract::DefaultBodyLimit;
use axum::routing::{get, patch, post, put};
use axum::Router;
use sqlx::SqlitePool;
use tower_http::cors::{Any, CorsLayer};
use tower_http::services::{ServeDir, ServeFile};
use tower_http::trace::TraceLayer;

#[derive(Clone)]
pub struct AppState {
    pub pool: SqlitePool,
    pub library_dir: PathBuf,
}

pub fn build_app(state: AppState, static_dir: Option<PathBuf>) -> Router {
    let api = Router::new()
        .route("/health", get(routes::vault::health))
        .route("/vault/sync", post(routes::vault::sync))
        // Folders
        .route(
            "/folders",
            get(routes::folders::list_folders).post(routes::folders::create_folder),
        )
        .route(
            "/folders/{id}",
            patch(routes::folders::update_folder).delete(routes::folders::delete_folder),
        )
        // Papers
        .route("/papers", get(routes::papers::list_papers))
        .route("/papers/reorder", put(routes::papers::reorder_papers))
        .route(
            "/papers/import-url",
            post(routes::papers::import_paper_from_url),
        )
        .route(
            "/papers/upload",
            post(routes::papers::upload_paper).layer(DefaultBodyLimit::max(100 * 1024 * 1024)),
        )
        .route(
            "/papers/{id}",
            get(routes::papers::get_paper)
                .patch(routes::papers::update_paper)
                .delete(routes::papers::delete_paper),
        )
        .route("/papers/{id}/pdf", get(routes::papers::serve_paper_pdf))
        // Notes
        .route(
            "/papers/{id}/note",
            get(routes::notes::get_note).put(routes::notes::put_note),
        )
        // Tags
        .route(
            "/tags",
            get(routes::tags::list_tags).post(routes::tags::create_tag),
        )
        .route(
            "/tags/{id}",
            patch(routes::tags::update_tag).delete(routes::tags::delete_tag),
        )
        .route("/papers/{id}/tags", put(routes::tags::set_paper_tags))
        // Links & Graph
        .route("/papers/{id}/links", get(routes::links::get_paper_links))
        .route("/links", post(routes::links::create_link))
        .route(
            "/links/{id}",
            patch(routes::links::update_link).delete(routes::links::delete_link),
        )
        .route("/graph", get(routes::links::get_graph));

    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    let mut app = Router::new()
        .nest("/api", api)
        .with_state(state)
        .layer(cors)
        .layer(TraceLayer::new_for_http());

    if let Some(dir) = static_dir {
        if dir.is_dir() {
            let index = dir.join("index.html");
            let serve = ServeDir::new(dir).fallback(ServeFile::new(index));
            app = app.fallback_service(serve);
        }
    }

    app
}
