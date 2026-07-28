use rusqlite::Connection;

const CURRENT_SCHEMA_VERSION: i64 = 2;

pub fn run_migrations(conn: &Connection) -> Result<(), String> {
    let mut version: i64 = conn
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .map_err(|e| e.to_string())?;

    if version < 1 {
        rebuild_json_tables(conn)?;
        conn.pragma_update(None, "user_version", 1)
            .map_err(|e| e.to_string())?;
        version = 1;
    }

    if version < 2 {
        create_artifact_table(conn)?;
        conn.pragma_update(None, "user_version", CURRENT_SCHEMA_VERSION)
            .map_err(|e| e.to_string())?;
    }

    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS tool (
            id TEXT PRIMARY KEY NOT NULL,
            data TEXT NOT NULL CHECK (json_valid(data)),
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_tool_status ON tool (json_extract(data, '$.status'));

        CREATE TABLE IF NOT EXISTS tool_group (
            id TEXT PRIMARY KEY NOT NULL,
            data TEXT NOT NULL CHECK (json_valid(data)),
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS tool_preferences (
            id TEXT PRIMARY KEY NOT NULL,
            data TEXT NOT NULL CHECK (json_valid(data)),
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS skill (
            id TEXT PRIMARY KEY NOT NULL,
            data TEXT NOT NULL CHECK (json_valid(data)),
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_skill_status ON skill (json_extract(data, '$.status'));

        CREATE TABLE IF NOT EXISTS mcp_server (
            id TEXT PRIMARY KEY NOT NULL,
            data TEXT NOT NULL CHECK (json_valid(data)),
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_mcp_type ON mcp_server (json_extract(data, '$.server_type'));

        CREATE TABLE IF NOT EXISTS artifact (
            id TEXT PRIMARY KEY NOT NULL,
            data TEXT NOT NULL CHECK (json_valid(data)),
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );
        CREATE UNIQUE INDEX IF NOT EXISTS idx_artifact_path_identity
            ON artifact (json_extract(data, '$.path_identity'));
        CREATE INDEX IF NOT EXISTS idx_artifact_category
            ON artifact (json_extract(data, '$.category'));
        CREATE INDEX IF NOT EXISTS idx_artifact_status
            ON artifact (json_extract(data, '$.status'));

        CREATE TABLE IF NOT EXISTS settings (
            id TEXT PRIMARY KEY NOT NULL,
            data TEXT NOT NULL CHECK (json_valid(data)),
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );
        ",
    )
    .map_err(|e| e.to_string())
}

fn create_artifact_table(conn: &Connection) -> Result<(), String> {
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    tx.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS artifact (
            id TEXT PRIMARY KEY NOT NULL,
            data TEXT NOT NULL CHECK (json_valid(data)),
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );
        CREATE UNIQUE INDEX IF NOT EXISTS idx_artifact_path_identity
            ON artifact (json_extract(data, '$.path_identity'));
        CREATE INDEX IF NOT EXISTS idx_artifact_category
            ON artifact (json_extract(data, '$.category'));
        CREATE INDEX IF NOT EXISTS idx_artifact_status
            ON artifact (json_extract(data, '$.status'));
        ",
    )
    .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())
}

fn rebuild_json_tables(conn: &Connection) -> Result<(), String> {
    let tables = [
        "tool",
        "tool_group",
        "tool_preferences",
        "skill",
        "mcp_server",
        "settings",
    ];
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;

    tx.execute_batch(
        "
        DROP INDEX IF EXISTS idx_tool_status;
        DROP INDEX IF EXISTS idx_skill_status;
        DROP INDEX IF EXISTS idx_mcp_type;
        ",
    )
    .map_err(|e| e.to_string())?;

    for table in tables {
        let exists: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)",
                [table],
                |row| row.get(0),
            )
            .map_err(|e| e.to_string())?;

        if exists {
            tx.execute_batch(&format!(
                "ALTER TABLE {table} RENAME TO {table}_legacy;\
                 CREATE TABLE {table} (\
                   id TEXT PRIMARY KEY NOT NULL,\
                   data TEXT NOT NULL CHECK (json_valid(data)),\
                   created_at TEXT NOT NULL,\
                   updated_at TEXT NOT NULL\
                 );\
                 INSERT INTO {table} (id, data, created_at, updated_at) \
                   SELECT id, json(data), created_at, updated_at FROM {table}_legacy;\
                 DROP TABLE {table}_legacy;"
            ))
            .map_err(|e| e.to_string())?;
        }
    }

    tx.commit().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use rusqlite::Connection;
    use serde_json::json;

    use super::{run_migrations, CURRENT_SCHEMA_VERSION};
    use crate::db::helpers::{db_get, db_put};
    use crate::db::schema::DbTable;

    #[test]
    fn migrations_accept_json_text_writes() {
        let conn = Connection::open_in_memory().unwrap();
        run_migrations(&conn).unwrap();

        db_put(&conn, DbTable::Settings, "app", &json!({ "theme": "dark" })).unwrap();
        let value = db_get(&conn, DbTable::Settings, "app").unwrap().unwrap();

        assert_eq!(value["theme"], "dark");
        assert_eq!(value["id"], "app");
    }

    #[test]
    fn version_one_database_upgrades_without_losing_existing_data() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "
            CREATE TABLE tool (
                id TEXT PRIMARY KEY NOT NULL,
                data TEXT NOT NULL CHECK (json_valid(data)),
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            INSERT INTO tool VALUES (
                'existing-tool',
                '{\"name\":\"Existing\"}',
                '2026-01-01T00:00:00Z',
                '2026-01-01T00:00:00Z'
            );
            PRAGMA user_version = 1;
            ",
        )
        .unwrap();

        run_migrations(&conn).unwrap();

        let version: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        let existing: String = conn
            .query_row(
                "SELECT data FROM tool WHERE id = 'existing-tool'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let artifact_table_exists: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='artifact')",
                [],
                |row| row.get(0),
            )
            .unwrap();

        assert_eq!(version, CURRENT_SCHEMA_VERSION);
        assert!(existing.contains("Existing"));
        assert!(artifact_table_exists);
        run_migrations(&conn).unwrap();
    }
}
