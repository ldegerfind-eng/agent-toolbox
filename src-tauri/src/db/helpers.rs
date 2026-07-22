use rusqlite::Connection;
use serde_json::Value;
use uuid::Uuid;

use crate::db::schema::DbTable;

pub fn db_get(conn: &Connection, table: DbTable, id: &str) -> Result<Option<Value>, String> {
    let mut stmt = conn
        .prepare(&format!(
            "SELECT data FROM {} WHERE id = ?1",
            table.as_str()
        ))
        .map_err(|e| e.to_string())?;
    let mut rows = stmt
        .query_map([id], |row| row.get::<_, String>(0))
        .map_err(|e| e.to_string())?;

    match rows.next() {
        Some(Ok(json_str)) => {
            let mut v: Value = serde_json::from_str(&json_str).map_err(|e| e.to_string())?;
            if let Some(obj) = v.as_object_mut() {
                obj.insert("id".into(), Value::String(id.to_string()));
            }
            Ok(Some(v))
        }
        Some(Err(e)) => Err(e.to_string()),
        None => Ok(None),
    }
}

pub fn db_list(
    conn: &Connection,
    table: DbTable,
    order_by: Option<&str>,
) -> Result<Vec<Value>, String> {
    let order = order_by.unwrap_or("created_at DESC");
    let mut stmt = conn
        .prepare(&format!(
            "SELECT id, data FROM {} ORDER BY {}",
            table.as_str(),
            order
        ))
        .map_err(|e| e.to_string())?;

    let rows = stmt
        .query_map([], |row| {
            let id: String = row.get(0)?;
            let json_str: String = row.get(1)?;
            Ok((id, json_str))
        })
        .map_err(|e| e.to_string())?;

    let mut result = Vec::new();
    for row in rows {
        let (id, json_str) = row.map_err(|e| e.to_string())?;
        let mut v: Value = serde_json::from_str(&json_str).map_err(|e| e.to_string())?;
        if let Some(obj) = v.as_object_mut() {
            obj.insert("id".into(), Value::String(id));
        }
        result.push(v);
    }
    Ok(result)
}

pub fn db_put(conn: &Connection, table: DbTable, id: &str, data: &Value) -> Result<(), String> {
    let now = chrono::Utc::now().to_rfc3339();
    let json_str = serde_json::to_string(data).map_err(|e| e.to_string())?;
    conn.execute(
        &format!(
            "INSERT INTO {} (id, data, created_at, updated_at) VALUES (?1, ?2, ?3, ?3)
             ON CONFLICT(id) DO UPDATE SET data = ?2, updated_at = ?3",
            table.as_str()
        ),
        rusqlite::params![id, json_str, now],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn db_create(conn: &Connection, table: DbTable, data: &Value) -> Result<String, String> {
    let id = Uuid::new_v4().to_string();
    db_put(conn, table, &id, data)?;
    Ok(id)
}

pub fn db_delete(conn: &Connection, table: DbTable, id: &str) -> Result<bool, String> {
    let n = conn
        .execute(
            &format!("DELETE FROM {} WHERE id = ?1", table.as_str()),
            [id],
        )
        .map_err(|e| e.to_string())?;
    Ok(n > 0)
}

#[allow(dead_code)]
pub fn db_count(conn: &Connection, table: DbTable) -> Result<i64, String> {
    conn.query_row(
        &format!("SELECT COUNT(*) FROM {}", table.as_str()),
        [],
        |row| row.get(0),
    )
    .map_err(|e| e.to_string())
}
