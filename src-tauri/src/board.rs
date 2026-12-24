//! 紧急 × 重要事项督办看板的本地后端存储。
//!
//! 数据落在应用数据目录下的独立 sqlite（`board.sqlite`），与 SAG 知识库索引库互不干扰：
//! - 事项（board_items）：标题 / 象限 / 状态 / 排序
//! - 动态（board_entries）：批示（order）与汇报（report）时间线
//! 另提供统计聚合与导出 / 导入（供迁移与多端手工同步）。
use crate::{error, AppState, CommandResult};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::State;

pub(crate) const KIND_ORDER: &str = "order";
pub(crate) const KIND_REPORT: &str = "report";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardEntry {
    pub id: i64,
    pub item_id: String,
    pub kind: String,
    pub text: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardItem {
    pub id: String,
    pub title: String,
    pub quadrant: String,
    pub status: String,
    pub position: i64,
    pub created_at: i64,
    pub updated_at: i64,
    #[serde(default)]
    pub entries: Vec<BoardEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardItemInput {
    pub id: String,
    pub title: String,
    pub quadrant: String,
    pub status: String,
    #[serde(default)]
    pub position: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardStats {
    pub total: i64,
    pub pending: i64,
    pub active: i64,
    pub done: i64,
    pub hold: i64,
    pub by_quadrant: ByQuadrant,
    /// 已完成 / 总数（hold 不计入分母也无妨，这里按全部事项计算）。
    pub completion_rate: f64,
    /// 从首次「批示」到首次「汇报」的平均毫秒数（无样本为 null）。
    pub avg_order_to_report_ms: Option<i64>,
    /// 超过 days 天仍未完成的事项数（pending / active）。
    pub overdue: i64,
    pub overdue_days: i64,
    /// 最老未完成事项的滞留天数。
    pub oldest_open_days: i64,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ByQuadrant {
    #[serde(rename = "do")]
    pub do_count: i64,
    pub schedule: i64,
    pub delegate: i64,
    pub eliminate: i64,
}

/// AI 批示建议的修正样本（自训练进化留痕）：用户采用建议前改过文本即记一条。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EvolutionRecord {
    pub id: String,
    pub item_id: String,
    pub item_title: String,
    pub at: i64,
    pub original: String,
    pub edited: String,
}

fn store_path(data_dir: &Path) -> PathBuf {
    data_dir.join("board.sqlite")
}

/// 修正样本流水（JSONL，追加写）：与 board.sqlite 同目录，便于一起备份/迁移。
fn evolution_path(data_dir: &Path) -> PathBuf {
    data_dir.join("opinion-evolution.jsonl")
}

fn connect(data_dir: &Path) -> CommandResult<Connection> {
    let connection = Connection::open(store_path(data_dir)).map_err(error)?;
    connection.busy_timeout(std::time::Duration::from_secs(5)).map_err(error)?;
    connection.pragma_update(None, "journal_mode", "WAL").map_err(error)?;
    connection.pragma_update(None, "foreign_keys", "ON").map_err(error)?;
    connection
        .execute_batch(
            "CREATE TABLE IF NOT EXISTS board_items(
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                quadrant TEXT NOT NULL,
                status TEXT NOT NULL,
                position INTEGER NOT NULL,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS board_entries(
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                item_id TEXT NOT NULL REFERENCES board_items(id) ON DELETE CASCADE,
                kind TEXT NOT NULL,
                text TEXT NOT NULL,
                created_at INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_board_entries_item ON board_entries(item_id, created_at);
             CREATE INDEX IF NOT EXISTS idx_board_items_quadrant ON board_items(quadrant, position);",
        )
        .map_err(error)?;
    Ok(connection)
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|value| value.as_millis() as i64)
        .unwrap_or(0)
}

/// 事项写入（新建或更新）。position 为空时：同象限最大值 +1，或保持原值。
fn save_item(connection: &Connection, input: &BoardItemInput) -> CommandResult<BoardItem> {
    let now = now_ms();
    let existing = connection
        .query_row(
            "SELECT created_at, position FROM board_items WHERE id=?1",
            params![input.id],
            |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)),
        )
        .optional()
        .map_err(error)?;
    let (created_at, position) = match existing {
        Some((created_at, position)) => (
            created_at,
            input.position.unwrap_or(position),
        ),
        None => {
            let next = connection
                .query_row(
                    "SELECT COALESCE(MAX(position),0)+1 FROM board_items WHERE quadrant=?1",
                    params![input.quadrant],
                    |row| row.get::<_, i64>(0),
                )
                .map_err(error)?;
            (now, input.position.unwrap_or(next))
        }
    };
    connection
        .execute(
            "INSERT INTO board_items(id,title,quadrant,status,position,created_at,updated_at)
             VALUES(?1,?2,?3,?4,?5,?6,?7)
             ON CONFLICT(id) DO UPDATE SET title=excluded.title, quadrant=excluded.quadrant,
                           status=excluded.status, position=excluded.position, updated_at=excluded.updated_at",
            params![input.id, input.title, input.quadrant, input.status, position, created_at, now],
        )
        .map_err(error)?;
    let mut item = list_items(connection)?
        .into_iter()
        .find(|item| item.id == input.id)
        .ok_or("保存后读取事项失败")?;
    item.entries = list_entries(connection, &item.id)?;
    Ok(item)
}

fn list_entries(connection: &Connection, item_id: &str) -> CommandResult<Vec<BoardEntry>> {
    let mut statement = connection
        .prepare("SELECT id,item_id,kind,text,created_at FROM board_entries WHERE item_id=?1 ORDER BY created_at,id")
        .map_err(error)?;
    let rows = statement
        .query_map(params![item_id], |row| {
            Ok(BoardEntry {
                id: row.get(0)?,
                item_id: row.get(1)?,
                kind: row.get(2)?,
                text: row.get(3)?,
                created_at: row.get(4)?,
            })
        })
        .map_err(error)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(error)
}

fn list_items(connection: &Connection) -> CommandResult<Vec<BoardItem>> {
    let mut statement = connection
        .prepare("SELECT id,title,quadrant,status,position,created_at,updated_at FROM board_items ORDER BY quadrant,position,created_at")
        .map_err(error)?;
    let rows = statement
        .query_map([], |row| {
            Ok(BoardItem {
                id: row.get(0)?,
                title: row.get(1)?,
                quadrant: row.get(2)?,
                status: row.get(3)?,
                position: row.get(4)?,
                created_at: row.get(5)?,
                updated_at: row.get(6)?,
                entries: Vec::new(),
            })
        })
        .map_err(error)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(error)
}

fn stats(connection: &Connection, overdue_days: i64) -> CommandResult<BoardStats> {
    let mut result = BoardStats { overdue_days, ..Default::default() };
    let mut statement = connection
        .prepare("SELECT quadrant,status,COUNT(*) FROM board_items GROUP BY quadrant,status")
        .map_err(error)?;
    let rows = statement.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, i64>(2)?))
    }).map_err(error)?;
    for row in rows {
        let (quadrant, status, count) = row.map_err(error)?;
        result.total += count;
        match status.as_str() {
            "pending" => result.pending += count,
            "active" => result.active += count,
            "done" => result.done += count,
            "hold" => result.hold += count,
            _ => {}
        }
        match quadrant.as_str() {
            "do" => result.by_quadrant.do_count += count,
            "schedule" => result.by_quadrant.schedule += count,
            "delegate" => result.by_quadrant.delegate += count,
            "eliminate" => result.by_quadrant.eliminate += count,
            _ => {}
        }
    }
    drop(statement);
    result.completion_rate = if result.total > 0 { result.done as f64 / result.total as f64 } else { 0.0 };
    // 平均响应时长：每个事项最早 order → 其后最早 report。
    let avg: Option<Option<i64>> = connection
        .query_row(
            "SELECT AVG(delta) FROM (
                 SELECT MIN(r.created_at) - MIN(o.created_at) AS delta
                 FROM board_items i
                 JOIN board_entries o ON o.item_id=i.id AND o.kind='order'
                 JOIN board_entries r ON r.item_id=i.id AND r.kind='report' AND r.created_at>=o.created_at
                 GROUP BY i.id
             )",
            [],
            |row| row.get(0),
        )
        .optional()
        .map_err(error)?;
    result.avg_order_to_report_ms = avg.flatten().map(|value| value.max(0));
    let cutoff = now_ms() - overdue_days * 24 * 60 * 60 * 1000;
    result.overdue = connection
        .query_row(
            "SELECT COUNT(*) FROM board_items WHERE status IN ('pending','active') AND created_at<?1",
            params![cutoff],
            |row| row.get(0),
        )
        .map_err(error)?;
    let oldest: Option<i64> = connection
        .query_row(
            "SELECT MIN(created_at) FROM board_items WHERE status IN ('pending','active')",
            [],
            |row| row.get(0),
        )
        .optional()
        .map_err(error)?
        .flatten();
    result.oldest_open_days = oldest
        .map(|value| ((now_ms() - value) / (24 * 60 * 60 * 1000)).max(0))
        .unwrap_or(0);
    Ok(result)
}

#[tauri::command(rename_all = "camelCase")]
pub(crate) fn board_list(state: State<'_, Arc<AppState>>) -> CommandResult<Vec<BoardItem>> {
    let connection = connect(&state.data_dir)?;
    let mut items = list_items(&connection)?;
    for item in &mut items {
        item.entries = list_entries(&connection, &item.id)?;
    }
    Ok(items)
}

#[tauri::command(rename_all = "camelCase")]
pub(crate) fn board_save(
    input: BoardItemInput,
    state: State<'_, Arc<AppState>>,
) -> CommandResult<BoardItem> {
    let connection = connect(&state.data_dir)?;
    save_item(&connection, &input)
}

#[tauri::command(rename_all = "camelCase")]
pub(crate) fn board_delete(id: String, state: State<'_, Arc<AppState>>) -> CommandResult<()> {
    let connection = connect(&state.data_dir)?;
    connection.execute("DELETE FROM board_items WHERE id=?1", params![id]).map_err(error)?;
    Ok(())
}

#[tauri::command(rename_all = "camelCase")]
pub(crate) fn board_add_entry(
    item_id: String,
    kind: String,
    text: String,
    state: State<'_, Arc<AppState>>,
) -> CommandResult<BoardEntry> {
    if kind != KIND_ORDER && kind != KIND_REPORT {
        return Err("kind 必须是 order 或 report".into());
    }
    let connection = connect(&state.data_dir)?;
    let now = now_ms();
    connection
        .execute(
            "INSERT INTO board_entries(item_id,kind,text,created_at) VALUES(?1,?2,?3,?4)",
            params![item_id, kind, text, now],
        )
        .map_err(error)?;
    let id = connection.last_insert_rowid();
    connection
        .execute("UPDATE board_items SET updated_at=?2 WHERE id=?1", params![item_id, now])
        .map_err(error)?;
    let entry = connection
        .query_row(
            "SELECT id,item_id,kind,text,created_at FROM board_entries WHERE id=?1",
            params![id],
            |row| {
                Ok(BoardEntry {
                    id: row.get(0)?,
                    item_id: row.get(1)?,
                    kind: row.get(2)?,
                    text: row.get(3)?,
                    created_at: row.get(4)?,
                })
            },
        )
        .map_err(error)?;
    Ok(entry)
}

#[tauri::command(rename_all = "camelCase")]
pub(crate) fn board_delete_entry(id: i64, state: State<'_, Arc<AppState>>) -> CommandResult<()> {
    let connection = connect(&state.data_dir)?;
    connection.execute("DELETE FROM board_entries WHERE id=?1", params![id]).map_err(error)?;
    Ok(())
}

#[tauri::command(rename_all = "camelCase")]
pub(crate) fn board_stats(
    overdue_days: Option<i64>,
    state: State<'_, Arc<AppState>>,
) -> CommandResult<BoardStats> {
    let connection = connect(&state.data_dir)?;
    stats(&connection, overdue_days.unwrap_or(7))
}

#[tauri::command(rename_all = "camelCase")]
pub(crate) fn board_export(state: State<'_, Arc<AppState>>) -> CommandResult<String> {
    let connection = connect(&state.data_dir)?;
    let mut items = list_items(&connection)?;
    for item in &mut items {
        item.entries = list_entries(&connection, &item.id)?;
    }
    serde_json::to_string(&items).map_err(error)
}

#[tauri::command(rename_all = "camelCase")]
pub(crate) fn board_import(
    payload: String,
    replace: Option<bool>,
    state: State<'_, Arc<AppState>>,
) -> CommandResult<usize> {
    let incoming: Vec<BoardItemInput> = serde_json::from_str(&payload).map_err(error)?;
    let connection = connect(&state.data_dir)?;
    if replace.unwrap_or(true) {
        connection.execute("DELETE FROM board_items", []).map_err(error)?;
    }
    let mut imported = 0;
    for item in incoming {
        save_item(&connection, &item)?;
        imported += 1;
    }
    Ok(imported)
}

#[tauri::command(rename_all = "camelCase")]
pub(crate) fn board_evolution_save(
    record: EvolutionRecord,
    state: State<'_, Arc<AppState>>,
) -> CommandResult<()> {
    let path = evolution_path(&state.data_dir);
    let line = serde_json::to_string(&record).map_err(error)?;
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(error)?;
    writeln!(file, "{line}").map_err(error)?;
    Ok(())
}

#[tauri::command(rename_all = "camelCase")]
pub(crate) fn board_evolution_list(state: State<'_, Arc<AppState>>) -> CommandResult<Vec<EvolutionRecord>> {
    let path = evolution_path(&state.data_dir);
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Ok(Vec::new());
    };
    Ok(raw
        .lines()
        .filter(|line| !line.trim().is_empty())
        .filter_map(|line| serde_json::from_str::<EvolutionRecord>(line).ok())
        .collect())
}

#[tauri::command(rename_all = "camelCase")]
pub(crate) fn board_evolution_clear(state: State<'_, Arc<AppState>>) -> CommandResult<()> {
    let _ = std::fs::remove_file(evolution_path(&state.data_dir));
    Ok(())
}
