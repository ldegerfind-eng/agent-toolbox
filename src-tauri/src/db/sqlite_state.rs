use rusqlite::Connection;

pub struct SqliteDbState {
    pub conn: std::sync::Mutex<Connection>,
    pub app_dir: std::path::PathBuf,
}

impl SqliteDbState {
    pub fn new(app_dir: &std::path::Path) -> Result<Self, String> {
        std::fs::create_dir_all(app_dir).map_err(|e| e.to_string())?;
        let db_path = app_dir.join("agent-toolbox.db");
        let conn = Connection::open(&db_path).map_err(|e| e.to_string())?;

        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")
            .map_err(|e| e.to_string())?;

        crate::db::migrations::run_migrations(&conn)?;

        Ok(Self {
            conn: std::sync::Mutex::new(conn),
            app_dir: app_dir.to_path_buf(),
        })
    }
}
