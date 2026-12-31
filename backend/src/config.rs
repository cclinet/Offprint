use std::env;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct Config {
    pub library_dir: PathBuf,
    pub static_dir: Option<PathBuf>,
    pub host: String,
    pub port: u16,
}

impl Config {
    pub fn from_env() -> Self {
        let library_dir = env::var("OFFPRINT_LIBRARY_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("./library"));

        let static_dir = env::var("OFFPRINT_STATIC_DIR")
            .map(PathBuf::from)
            .ok()
            .or_else(|| {
                let candidates = [
                    PathBuf::from("./frontend/dist"),
                    PathBuf::from("../frontend/dist"),
                ];
                candidates.into_iter().find(|p| p.is_dir())
            });

        let host = env::var("OFFPRINT_HOST").unwrap_or_else(|_| "127.0.0.1".to_string());
        let port = env::var("OFFPRINT_PORT")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(3000);

        Self {
            library_dir,
            static_dir,
            host,
            port,
        }
    }

    pub fn db_path(&self) -> PathBuf {
        self.library_dir.join(".offprint").join("offprint.db")
    }
}
