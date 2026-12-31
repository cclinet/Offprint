use std::net::SocketAddr;

use offprint_backend::config::Config;
use offprint_backend::db::init_db;
use offprint_backend::{build_app, AppState};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("offprint_backend=info,tower_http=info")),
        )
        .init();

    let cfg = Config::from_env();
    tokio::fs::create_dir_all(&cfg.library_dir).await?;

    let pool = init_db(&cfg.db_path()).await?;
    let state = AppState {
        pool,
        library_dir: cfg.library_dir.clone(),
    };

    let app = build_app(state, cfg.static_dir.clone());
    let addr: SocketAddr = format!("{}:{}", cfg.host, cfg.port).parse()?;

    tracing::info!(
        "Offprint listening on http://{} (library: {})",
        addr,
        cfg.library_dir.display()
    );
    if let Some(ref sdir) = cfg.static_dir {
        tracing::info!("Serving frontend static assets from {}", sdir.display());
    }

    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}
