use crate::reference_ext;
use crate::store::{hash, now, Store};
use anyhow::Result;
use rusqlite::params;
use sag_protocol::reference::*;
use std::collections::HashSet;

pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS reference_attachments(
 id TEXT PRIMARY KEY, item_id TEXT NOT NULL, path TEXT NOT NULL, title TEXT NOT NULL DEFAULT '',
 mime TEXT NOT NULL DEFAULT '', size INTEGER NOT NULL DEFAULT 0, hash TEXT NOT NULL DEFAULT '', created_at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS reference_relations(item_id TEXT NOT NULL, related_id TEXT NOT NULL, PRIMARY KEY(item_id, related_id));
CREATE TABLE IF NOT EXISTS reference_saved_searches(
 id TEXT PRIMARY KEY, name TEXT NOT NULL, query TEXT NOT NULL, sort TEXT NOT NULL DEFAULT 'updated',
 collection TEXT, tag TEXT, created_at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS reference_tag_meta(tag TEXT PRIMARY KEY, color TEXT NOT NULL DEFAULT '', auto INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS reference_auto_tags(id TEXT PRIMARY KEY, pattern TEXT NOT NULL, tag TEXT NOT NULL, created_at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS reference_feeds(id TEXT PRIMARY KEY, url TEXT NOT NULL, title TEXT NOT NULL DEFAULT '', last_fetch INTEGER NOT NULL DEFAULT 0, created_at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS reference_group_libs(id TEXT PRIMARY KEY, name TEXT NOT NULL, share_code TEXT NOT NULL UNIQUE, read_only INTEGER NOT NULL DEFAULT 0, created_at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS reference_settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS reference_authors(item_id TEXT NOT NULL, name_norm TEXT NOT NULL, display TEXT NOT NULL, PRIMARY KEY(item_id, name_norm));
CREATE TABLE IF NOT EXISTS reference_item_tags(item_id TEXT NOT NULL, tag_norm TEXT NOT NULL, display TEXT NOT NULL, PRIMARY KEY(item_id, tag_norm));
";

pub(crate) fn migrate(db: &rusqlite::Connection) -> Result<()> {
    let has: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM pragma_table_info('reference_items') WHERE name='deleted_at')", [], |r| r.get(0))?;
    if !has {
        db.execute("ALTER TABLE reference_items ADD COLUMN deleted_at INTEGER", [])?;
    }
    Ok(())
}

const COLS: &str = "id,kind,title,authors,year,venue,doi,url,summary,title_translated,summary_translated,tags,collections,file_path,volume,issue,pages,publisher,isbn,language,extra,created_at,updated_at,deleted_at";

fn list(text: &str) -> Vec<String> {
    serde_json::from_str(text).unwrap_or_default()
}

fn row(item: &rusqlite::Row) -> rusqlite::Result<Reference> {
    Ok(Reference {
        id: item.get(0)?,
        kind: item.get(1)?,
        title: item.get(2)?,
        authors: list(&item.get::<_, String>(3)?),
        year: item.get(4)?,
        venue: item.get(5)?,
        doi: item.get(6)?,
        url: item.get(7)?,
        summary: item.get(8)?,
        title_translated: item.get(9)?,
        summary_translated: item.get(10)?,
        tags: list(&item.get::<_, String>(11)?),
        collections: list(&item.get::<_, String>(12)?),
        file_path: item.get(13)?,
        volume: item.get(14)?,
        issue: item.get(15)?,
        pages: item.get(16)?,
        publisher: item.get(17)?,
        isbn: item.get(18)?,
        language: item.get(19)?,
        extra: item.get(20)?,
        created_at: item.get(21)?,
        updated_at: item.get(22)?,
        deleted_at: item.get(23)?,
    })
}

impl Store {
    fn find_reference_row(&self, id: &str) -> Result<Option<Reference>> {
        let db = self.connection();
        let mut stmt = db.prepare(&format!("SELECT {COLS} FROM reference_items WHERE id=?1"))?;
        let mut rows = stmt.query_map(params![id], row)?;
        Ok(rows.next().transpose()?)
    }

    pub fn reference_exists(&self, id: &str) -> Result<bool> {
        let db = self.connection();
        let found: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM reference_items WHERE id=?1)", params![id], |r| r.get(0))?;
        Ok(found)
    }

    /// 维护作者/标签规范化表，供标签统计与自动补全使用。
    pub fn index_reference(&self, r: &Reference) -> Result<()> {
        let db = self.connection();
        db.execute("DELETE FROM reference_authors WHERE item_id=?1", params![r.id])?;
        db.execute("DELETE FROM reference_item_tags WHERE item_id=?1", params![r.id])?;
        for author in &r.authors {
            let norm = crate::reference::normalize_author(author);
            if norm.is_empty() {
                continue;
            }
            db.execute("INSERT OR REPLACE INTO reference_authors(item_id,name_norm,display) VALUES(?1,?2,?3)", params![r.id, norm.to_lowercase(), norm])?;
        }
        for tag in &r.tags {
            let norm = crate::reference::normalize_tag(tag);
            if norm.is_empty() {
                continue;
            }
            db.execute("INSERT OR REPLACE INTO reference_item_tags(item_id,tag_norm,display) VALUES(?1,?2,?3)", params![r.id, norm, tag.trim()])?;
        }
        Ok(())
    }

    pub fn trash(&self) -> Result<Vec<Reference>> {
        let db = self.connection();
        let mut stmt = db.prepare(&format!("SELECT {COLS} FROM reference_items WHERE deleted_at IS NOT NULL ORDER BY deleted_at DESC, updated_at DESC"))?;
        let rows = stmt.query_map([], row)?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn restore_reference(&self, id: &str) -> Result<Reference> {
        let changed = self.connection().execute("UPDATE reference_items SET deleted_at=NULL, updated_at=?1 WHERE id=?2", params![now(), id])?;
        anyhow::ensure!(changed > 0, "未找到文献：{id}");
        self.find_reference_row(id)?.ok_or_else(|| anyhow::anyhow!("未找到文献：{id}"))
    }

    pub fn purge_reference(&self, id: &str) -> Result<()> {
        let db = self.connection();
        db.execute("DELETE FROM reference_items WHERE id=?1", params![id])?;
        for table in ["reference_attachments", "reference_item_notes", "reference_annotations", "reference_authors", "reference_item_tags"] {
            db.execute(&format!("DELETE FROM {table} WHERE item_id=?1"), params![id])?;
        }
        db.execute("DELETE FROM reference_relations WHERE item_id=?1 OR related_id=?1", params![id])?;
        Ok(())
    }

    pub fn empty_trash(&self) -> Result<usize> {
        let ids: Vec<String> = self.trash()?.into_iter().map(|r| r.id).collect();
        for id in &ids {
            self.purge_reference(id)?;
        }
        Ok(ids.len())
    }

    pub fn undo_delete(&self) -> Result<Option<Reference>> {
        let latest: Option<String> = self
            .connection()
            .query_row("SELECT id FROM reference_items WHERE deleted_at IS NOT NULL ORDER BY deleted_at DESC, rowid DESC LIMIT 1", [], |r| r.get(0))
            .ok();
        match latest {
            Some(id) => Ok(Some(self.restore_reference(&id)?)),
            None => Ok(None),
        }
    }

    pub fn batch_delete(&self, ids: &[String]) -> Result<usize> {
        let stamp = now();
        let db = self.connection();
        let mut changed = 0;
        for id in ids {
            changed += db.execute("UPDATE reference_items SET deleted_at=?1 WHERE id=?2 AND deleted_at IS NULL", params![stamp, id])?;
        }
        Ok(changed)
    }

    pub fn batch_restore(&self, ids: &[String]) -> Result<usize> {
        let mut changed = 0;
        for id in ids {
            changed += self.connection().execute("UPDATE reference_items SET deleted_at=NULL WHERE id=?1 AND deleted_at IS NOT NULL", params![id])?;
        }
        Ok(changed)
    }

    pub fn batch_purge(&self, ids: &[String]) -> Result<usize> {
        for id in ids {
            self.purge_reference(id)?;
        }
        Ok(ids.len())
    }

    fn mutate_each(&self, ids: &[String], mut change: impl FnMut(&mut Reference) -> bool) -> Result<usize> {
        let mut changed = 0;
        for id in ids {
            if let Some(mut r) = self.find_reference_row(id)? {
                if change(&mut r) {
                    self.save_reference(&r)?;
                    changed += 1;
                }
            }
        }
        Ok(changed)
    }

    pub fn batch_add_to_collection(&self, ids: &[String], collection: &str) -> Result<usize> {
        let collection = collection.trim();
        anyhow::ensure!(!collection.is_empty(), "集合名不能为空");
        self.mutate_each(ids, |r| {
            if r.collections.iter().any(|c| c == collection) {
                return false;
            }
            r.collections.push(collection.to_string());
            true
        })
    }

    pub fn batch_remove_from_collection(&self, ids: &[String], collection: &str) -> Result<usize> {
        let collection = collection.trim();
        self.mutate_each(ids, |r| {
            let before = r.collections.len();
            r.collections.retain(|c| c != collection && !c.starts_with(&format!("{collection}/")));
            r.collections.len() != before
        })
    }

    pub fn batch_tag(&self, ids: &[String], tags: &[String]) -> Result<usize> {
        let normalized: Vec<String> = tags.iter().map(|t| crate::reference::normalize_tag(t)).filter(|t| !t.is_empty()).collect();
        anyhow::ensure!(!normalized.is_empty(), "缺少标签");
        self.mutate_each(ids, |r| {
            let mut changed = false;
            for tag in &normalized {
                if !r.tags.iter().any(|t| crate::reference::normalize_tag(t) == *tag) {
                    r.tags.push(tag.clone());
                    changed = true;
                }
            }
            changed
        })
    }

    pub fn batch_move_collection(&self, ids: &[String], from: &str, to: &str) -> Result<usize> {
        let from = from.trim();
        let to = to.trim();
        anyhow::ensure!(!from.is_empty() && !to.is_empty(), "缺少集合名");
        self.mutate_each(ids, |r| {
            let mut changed = false;
            for c in r.collections.iter_mut() {
                if c == from {
                    *c = to.to_string();
                    changed = true;
                } else if let Some(rest) = c.strip_prefix(&format!("{from}/")) {
                    *c = format!("{to}/{rest}");
                    changed = true;
                }
            }
            changed
        })
    }

    pub fn merge_references(&self, ids: &[String]) -> Result<Reference> {
        anyhow::ensure!(ids.len() >= 2, "至少选择两条文献才能合并");
        let target_id = ids[0].clone();
        let mut target = self.find_reference_row(&target_id)?.ok_or_else(|| anyhow::anyhow!("未找到文献：{target_id}"))?;
        for id in &ids[1..] {
            let Some(other) = self.find_reference_row(id)? else { continue };
            if target.summary.trim().is_empty() {
                target.summary = other.summary.clone();
            }
            if target.title_translated.is_none() {
                target.title_translated = other.title_translated.clone();
            }
            if target.summary_translated.is_none() {
                target.summary_translated = other.summary_translated.clone();
            }
            for field in ["volume", "issue", "pages", "publisher", "isbn", "language", "extra", "venue", "doi", "url"] {
                let other_value = match field {
                    "volume" => &other.volume,
                    "issue" => &other.issue,
                    "pages" => &other.pages,
                    "publisher" => &other.publisher,
                    "isbn" => &other.isbn,
                    "language" => &other.language,
                    "extra" => &other.extra,
                    "venue" => &other.venue,
                    "doi" => &other.doi,
                    _ => &other.url,
                };
                let target_value = match field {
                    "volume" => &mut target.volume,
                    "issue" => &mut target.issue,
                    "pages" => &mut target.pages,
                    "publisher" => &mut target.publisher,
                    "isbn" => &mut target.isbn,
                    "language" => &mut target.language,
                    "extra" => &mut target.extra,
                    "venue" => &mut target.venue,
                    "doi" => &mut target.doi,
                    _ => &mut target.url,
                };
                if target_value.trim().is_empty() {
                    *target_value = other_value.clone();
                }
            }
            for tag in &other.tags {
                if !target.tags.iter().any(|t| crate::reference::normalize_tag(t) == crate::reference::normalize_tag(tag)) {
                    target.tags.push(tag.clone());
                }
            }
            for collection in &other.collections {
                if !target.collections.contains(collection) {
                    target.collections.push(collection.clone());
                }
            }
            for author in &other.authors {
                if !target.authors.iter().any(|a| crate::reference::normalize_author(a) == crate::reference::normalize_author(author)) {
                    target.authors.push(author.clone());
                }
            }
            let db = self.connection();
            db.execute("UPDATE reference_attachments SET item_id=?1 WHERE item_id=?2", params![target_id, id])?;
            db.execute("UPDATE reference_item_notes SET item_id=?1 WHERE item_id=?2", params![target_id, id])?;
            db.execute("UPDATE reference_annotations SET item_id=?1 WHERE item_id=?2", params![target_id, id])?;
            db.execute("UPDATE OR IGNORE reference_relations SET item_id=?1 WHERE item_id=?2", params![target_id, id])?;
            db.execute("DELETE FROM reference_relations WHERE item_id=?1 OR related_id=?1", params![id])?;
            drop(db);
            self.purge_reference(id)?;
        }
        self.save_reference(&target)
    }

    pub fn duplicate_groups(&self) -> Result<Vec<Vec<String>>> {
        Ok(reference_ext::duplicate_groups(&self.references()?))
    }

    pub fn search_references(&self, query: &SearchQuery) -> Result<Vec<Reference>> {
        let items = if query.include_trash {
            let db = self.connection();
            let mut stmt = db.prepare(&format!("SELECT {COLS} FROM reference_items ORDER BY updated_at DESC"))?;
            let rows = stmt.query_map([], row)?.collect::<rusqlite::Result<Vec<_>>>()?;
            rows
        } else {
            self.references()?
        };
        let with_attachment: HashSet<String> = {
            let db = self.connection();
            let mut stmt = db.prepare("SELECT DISTINCT item_id FROM reference_attachments")?;
            let rows = stmt.query_map([], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<HashSet<_>>>()?;
            rows
        };
        Ok(items.into_iter().filter(|r| reference_ext::matches_query(r, query, with_attachment.contains(&r.id))).collect())
    }

    pub fn attachments(&self, item_id: &str) -> Result<Vec<Attachment>> {
        let db = self.connection();
        let mut stmt = db.prepare("SELECT id,item_id,path,title,mime,size,hash,created_at FROM reference_attachments WHERE item_id=?1 ORDER BY created_at, id")?;
        let rows = stmt
            .query_map(params![item_id], |r| {
                Ok(Attachment { id: r.get(0)?, item_id: r.get(1)?, path: r.get(2)?, title: r.get(3)?, mime: r.get(4)?, size: r.get(5)?, hash: r.get(6)?, created_at: r.get(7)? })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn add_attachment(&self, input: &Attachment) -> Result<Attachment> {
        anyhow::ensure!(!input.item_id.trim().is_empty(), "缺少文献 id");
        anyhow::ensure!(!input.path.trim().is_empty(), "缺少附件路径");
        let mut a = input.clone();
        let db = self.connection();
        let existing: Option<String> = if !a.hash.trim().is_empty() {
            db.query_row("SELECT id FROM reference_attachments WHERE item_id=?1 AND hash=?2 LIMIT 1", params![a.item_id, a.hash], |r| r.get(0)).ok()
        } else {
            db.query_row("SELECT id FROM reference_attachments WHERE item_id=?1 AND path=?2 AND size=?3 LIMIT 1", params![a.item_id, a.path, a.size], |r| r.get(0)).ok()
        };
        if let Some(id) = existing {
            let mut stmt = db.prepare("SELECT id,item_id,path,title,mime,size,hash,created_at FROM reference_attachments WHERE id=?1")?;
            let found = stmt.query_row(params![id], |r| Ok(Attachment { id: r.get(0)?, item_id: r.get(1)?, path: r.get(2)?, title: r.get(3)?, mime: r.get(4)?, size: r.get(5)?, hash: r.get(6)?, created_at: r.get(7)? }))?;
            return Ok(found);
        }
        let stamp = now();
        if a.id.trim().is_empty() {
            a.id = hash(format!("attachment\n{}\n{}\n{stamp}", a.item_id, a.path).as_bytes());
        }
        if a.created_at == 0 {
            a.created_at = stamp;
        }
        if a.mime.trim().is_empty() {
            a.mime = mime_for(&a.path).to_string();
        }
        if a.size == 0 {
            a.size = std::fs::metadata(&a.path).map(|m| m.len() as i64).unwrap_or(0);
        }
        db.execute(
            "INSERT INTO reference_attachments(id,item_id,path,title,mime,size,hash,created_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
            params![a.id, a.item_id, a.path, a.title, a.mime, a.size, a.hash, a.created_at],
        )?;
        Ok(a)
    }

    pub fn delete_attachment(&self, id: &str) -> Result<()> {
        self.connection().execute("DELETE FROM reference_attachments WHERE id=?1", params![id])?;
        Ok(())
    }

    pub fn dedupe_attachments(&self, item_id: Option<&str>) -> Result<usize> {
        let all: Vec<Attachment> = {
            let db = self.connection();
            let sql = match item_id {
                Some(_) => "SELECT id,item_id,path,title,mime,size,hash,created_at FROM reference_attachments WHERE item_id=?1 ORDER BY created_at, id",
                None => "SELECT id,item_id,path,title,mime,size,hash,created_at FROM reference_attachments ORDER BY created_at, id",
            };
            let mut stmt = db.prepare(sql)?;
            let rows: Vec<Attachment> = if let Some(id) = item_id {
                let rows = stmt.query_map(params![id], |r| Ok(Attachment { id: r.get(0)?, item_id: r.get(1)?, path: r.get(2)?, title: r.get(3)?, mime: r.get(4)?, size: r.get(5)?, hash: r.get(6)?, created_at: r.get(7)? }))?.collect::<rusqlite::Result<Vec<_>>>()?;
                rows
            } else {
                let rows = stmt.query_map([], |r| Ok(Attachment { id: r.get(0)?, item_id: r.get(1)?, path: r.get(2)?, title: r.get(3)?, mime: r.get(4)?, size: r.get(5)?, hash: r.get(6)?, created_at: r.get(7)? }))?.collect::<rusqlite::Result<Vec<_>>>()?;
                rows
            };
            rows
        };
        let mut seen: HashSet<String> = HashSet::new();
        let mut removed = 0;
        for a in all {
            let key = if !a.hash.trim().is_empty() { format!("{}:{}", a.item_id, a.hash) } else { format!("{}:{}:{}", a.item_id, a.path, a.size) };
            if seen.insert(key) {
                continue;
            }
            self.delete_attachment(&a.id)?;
            removed += 1;
        }
        Ok(removed)
    }

    pub fn relations(&self, item_id: &str) -> Result<Vec<Relation>> {
        let db = self.connection();
        let mut stmt = db.prepare("SELECT item_id,related_id FROM reference_relations WHERE item_id=?1 ORDER BY item_id, related_id")?;
        let rows = stmt.query_map(params![item_id], |r| Ok(Relation { item_id: r.get(0)?, related_id: r.get(1)? }))?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn add_relation(&self, item_id: &str, related_id: &str) -> Result<()> {
        anyhow::ensure!(!item_id.trim().is_empty() && !related_id.trim().is_empty(), "缺少文献 id");
        anyhow::ensure!(item_id != related_id, "不能关联自身");
        let db = self.connection();
        db.execute("INSERT OR IGNORE INTO reference_relations(item_id,related_id) VALUES(?1,?2)", params![item_id, related_id])?;
        db.execute("INSERT OR IGNORE INTO reference_relations(item_id,related_id) VALUES(?1,?2)", params![related_id, item_id])?;
        Ok(())
    }

    pub fn remove_relation(&self, item_id: &str, related_id: &str) -> Result<()> {
        let db = self.connection();
        db.execute("DELETE FROM reference_relations WHERE (item_id=?1 AND related_id=?2) OR (item_id=?2 AND related_id=?1)", params![item_id, related_id])?;
        Ok(())
    }

    pub fn saved_searches(&self) -> Result<Vec<SavedSearch>> {
        let db = self.connection();
        let mut stmt = db.prepare("SELECT id,name,query,sort,collection,tag,created_at FROM reference_saved_searches ORDER BY created_at DESC")?;
        let rows = stmt
            .query_map([], |r| Ok(SavedSearch { id: r.get(0)?, name: r.get(1)?, query: r.get(2)?, sort: r.get(3)?, collection: r.get(4)?, tag: r.get(5)?, created_at: r.get(6)? }))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn save_search(&self, name: &str, query: &str, sort: Option<&str>, collection: Option<&str>, tag: Option<&str>) -> Result<SavedSearch> {
        let name = name.trim();
        anyhow::ensure!(!name.is_empty(), "搜索名称不能为空");
        let stamp = now();
        let id = hash(format!("search\n{name}\n{stamp}").as_bytes());
        let sort = sort.unwrap_or("updated").to_string();
        self.connection().execute(
            "INSERT INTO reference_saved_searches(id,name,query,sort,collection,tag,created_at) VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![id, name, query, sort, collection, tag, stamp],
        )?;
        Ok(SavedSearch { id, name: name.to_string(), query: query.to_string(), sort, collection: collection.map(str::to_string), tag: tag.map(str::to_string), created_at: stamp })
    }

    pub fn delete_saved_search(&self, id: &str) -> Result<()> {
        self.connection().execute("DELETE FROM reference_saved_searches WHERE id=?1", params![id])?;
        Ok(())
    }

    pub fn tags_info(&self) -> Result<Vec<TagInfo>> {
        let meta: Vec<(String, String, bool)> = {
            let db = self.connection();
            let mut stmt = db.prepare("SELECT tag, color, auto FROM reference_tag_meta ORDER BY tag")?;
            let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, i64>(2)? != 0)))?.collect::<rusqlite::Result<Vec<_>>>()?;
            rows
        };
        let mut counts: std::collections::HashMap<String, i64> = std::collections::HashMap::new();
        for r in self.references()? {
            let mut seen: HashSet<String> = HashSet::new();
            for t in &r.tags {
                let norm = crate::reference::normalize_tag(t);
                if !norm.is_empty() && seen.insert(norm.clone()) {
                    *counts.entry(norm).or_insert(0) += 1;
                }
            }
        }
        let mut tags: Vec<TagInfo> = Vec::new();
        for (tag, color, auto) in meta {
            let count = counts.get(&tag).copied().unwrap_or(0);
            tags.push(TagInfo { tag, color, auto, count });
        }
        for (tag, count) in counts {
            if !tags.iter().any(|t| t.tag == tag) {
                tags.push(TagInfo { tag, color: String::new(), auto: false, count });
            }
        }
        tags.sort_by(|a, b| b.count.cmp(&a.count).then(a.tag.cmp(&b.tag)));
        Ok(tags)
    }

    pub fn set_tag_color(&self, tag: &str, color: &str) -> Result<()> {
        let tag = crate::reference::normalize_tag(tag);
        anyhow::ensure!(!tag.is_empty(), "缺少标签");
        let db = self.connection();
        db.execute("INSERT INTO reference_tag_meta(tag,color) VALUES(?1,?2) ON CONFLICT(tag) DO UPDATE SET color=excluded.color", params![tag, color.trim()])?;
        Ok(())
    }

    pub fn auto_tag_rules(&self) -> Result<Vec<AutoTagRule>> {
        let db = self.connection();
        let mut stmt = db.prepare("SELECT id,pattern,tag FROM reference_auto_tags ORDER BY created_at, id")?;
        { let rows = stmt.query_map([], |r| Ok(AutoTagRule { id: r.get(0)?, pattern: r.get(1)?, tag: r.get(2)? }))?.collect::<rusqlite::Result<Vec<_>>>()?; Ok(rows) }
    }

    pub fn add_auto_tag_rule(&self, pattern: &str, tag: &str) -> Result<AutoTagRule> {
        let pattern = pattern.trim();
        let tag = crate::reference::normalize_tag(tag);
        anyhow::ensure!(!pattern.is_empty() && !tag.is_empty(), "缺少规则内容");
        let stamp = now();
        let id = hash(format!("autotag\n{pattern}\n{tag}\n{stamp}").as_bytes());
        self.connection().execute("INSERT INTO reference_auto_tags(id,pattern,tag,created_at) VALUES(?1,?2,?3,?4)", params![id, pattern, tag, stamp])?;
        let db = self.connection();
        let auto: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM reference_tag_meta WHERE tag=?1 AND auto=1)", params![tag], |r| r.get(0))?;
        if !auto {
            db.execute("INSERT INTO reference_tag_meta(tag,color,auto) VALUES(?1,'',1) ON CONFLICT(tag) DO UPDATE SET auto=1", params![tag])?;
        }
        Ok(AutoTagRule { id, pattern: pattern.to_string(), tag })
    }

    pub fn delete_auto_tag_rule(&self, id: &str) -> Result<()> {
        self.connection().execute("DELETE FROM reference_auto_tags WHERE id=?1", params![id])?;
        Ok(())
    }

    pub fn apply_auto_tags(&self) -> Result<usize> {
        let rules = self.auto_tag_rules()?;
        let ids: Vec<String> = self.references()?.into_iter().map(|r| r.id).collect();
        self.mutate_each(&ids, |r| {
            let mut changed = false;
            let hay = format!("{} {} {} {}", r.title, r.summary, r.venue, r.extra).to_lowercase();
            for rule in &rules {
                if hay.contains(&rule.pattern.to_lowercase()) && !r.tags.iter().any(|t| crate::reference::normalize_tag(t) == rule.tag) {
                    r.tags.push(rule.tag.clone());
                    changed = true;
                }
            }
            changed
        })
    }

    pub fn import_endnote(&self, text: &str) -> Result<Vec<Reference>> {
        let mut saved = Vec::new();
        for reference in reference_ext::parse_endnote_xml(text) {
            saved.push(self.save_reference(&reference)?);
        }
        Ok(saved)
    }

    pub fn import_zotero(&self, text: &str) -> Result<Vec<Reference>> {
        let mut saved = Vec::new();
        for reference in reference_ext::parse_zotero_json(text) {
            saved.push(self.save_reference(&reference)?);
        }
        Ok(saved)
    }

    pub fn import_biblatex(&self, text: &str) -> Result<Vec<Reference>> {
        let mut saved = Vec::new();
        for reference in crate::store::parse_bibtex(text) {
            saved.push(self.save_reference(&reference)?);
        }
        Ok(saved)
    }

    pub fn feeds(&self) -> Result<Vec<Feed>> {
        let db = self.connection();
        let mut stmt = db.prepare("SELECT id,url,title,last_fetch FROM reference_feeds ORDER BY created_at DESC")?;
        { let rows = stmt.query_map([], |r| Ok(Feed { id: r.get(0)?, url: r.get(1)?, title: r.get(2)?, last_fetch: r.get(3)? }))?.collect::<rusqlite::Result<Vec<_>>>()?; Ok(rows) }
    }

    pub fn add_feed(&self, url: &str) -> Result<Feed> {
        let url = url.trim();
        anyhow::ensure!(!url.is_empty(), "缺少订阅地址");
        let stamp = now();
        let id = hash(format!("feed\n{url}").as_bytes());
        let title = url.split("//").nth(1).unwrap_or(url).split('/').next().unwrap_or(url).to_string();
        self.connection().execute("INSERT OR REPLACE INTO reference_feeds(id,url,title,last_fetch,created_at) VALUES(?1,?2,?3,0,?4)", params![id, url, title, stamp])?;
        Ok(Feed { id, url: url.to_string(), title, last_fetch: 0 })
    }

    pub fn delete_feed(&self, id: &str) -> Result<()> {
        self.connection().execute("DELETE FROM reference_feeds WHERE id=?1", params![id])?;
        Ok(())
    }

    pub fn feed(&self, id: &str) -> Result<Feed> {
        let db = self.connection();
        db.query_row("SELECT id,url,title,last_fetch FROM reference_feeds WHERE id=?1", params![id], |r| Ok(Feed { id: r.get(0)?, url: r.get(1)?, title: r.get(2)?, last_fetch: r.get(3)? })).map_err(|_| anyhow::anyhow!("未找到订阅：{id}"))
    }

    pub fn mark_feed_fetched(&self, id: &str) -> Result<()> {
        self.connection().execute("UPDATE reference_feeds SET last_fetch=?1 WHERE id=?2", params![now(), id])?;
        Ok(())
    }

    pub fn group_libraries(&self) -> Result<Vec<GroupLibrary>> {
        let db = self.connection();
        let mut stmt = db.prepare("SELECT id,name,share_code,read_only FROM reference_group_libs ORDER BY created_at DESC")?;
        { let rows = stmt.query_map([], |r| Ok(GroupLibrary { id: r.get(0)?, name: r.get(1)?, share_code: r.get(2)?, read_only: r.get::<_, i64>(3)? != 0 }))?.collect::<rusqlite::Result<Vec<_>>>()?; Ok(rows) }
    }

    pub fn create_group_library(&self, name: &str) -> Result<GroupLibrary> {
        let name = name.trim();
        anyhow::ensure!(!name.is_empty(), "群组库名称不能为空");
        let stamp = now();
        let id = hash(format!("group\n{name}\n{stamp}").as_bytes());
        let share_code = hash(format!("share\n{id}\n{stamp}").as_bytes())[..12.min(hash(format!("share\n{id}").as_bytes()).len())].to_string();
        let share_code = if share_code.len() < 8 { format!("{share_code}{stamp}") } else { share_code };
        self.connection().execute("INSERT INTO reference_group_libs(id,name,share_code,read_only,created_at) VALUES(?1,?2,?3,0,?4)", params![id, name, share_code, stamp])?;
        Ok(GroupLibrary { id, name: name.to_string(), share_code, read_only: false })
    }

    pub fn delete_group_library(&self, id: &str) -> Result<()> {
        self.connection().execute("DELETE FROM reference_group_libs WHERE id=?1", params![id])?;
        Ok(())
    }

    fn group_marker(&self, id: &str) -> Result<String> {
        let name: String = self.connection().query_row("SELECT name FROM reference_group_libs WHERE id=?1", params![id], |r| r.get(0)).map_err(|_| anyhow::anyhow!("未找到群组库：{id}"))?;
        Ok(format!("群组/{name}"))
    }

    pub fn group_snapshot(&self, id: &str) -> Result<String> {
        let marker = self.group_marker(id)?;
        let items: Vec<Reference> = self.references()?.into_iter().filter(|r| r.collections.iter().any(|c| c == &marker || c.starts_with(&format!("{marker}/")))).collect();
        Ok(reference_ext::library_snapshot(&items))
    }

    pub fn group_import(&self, id: &str, snapshot: &str) -> Result<usize> {
        let marker = self.group_marker(id)?;
        let value: serde_json::Value = serde_json::from_str(snapshot).map_err(|e| anyhow::anyhow!("群组快照无效：{e}"))?;
        let items_value = value.get("items").cloned().unwrap_or(value);
        let items: Vec<Reference> = serde_json::from_value(items_value).map_err(|e| anyhow::anyhow!("群组条目无效：{e}"))?;
        let existing = self.references()?;
        let mut imported = 0;
        for mut r in items {
            let dup = existing.iter().find(|e| (!e.doi.trim().is_empty() && e.doi.eq_ignore_ascii_case(r.doi.trim())) || (!e.title.trim().is_empty() && reference_ext::normalize_title(&e.title) == reference_ext::normalize_title(&r.title)));
            if let Some(found) = dup {
                if !found.collections.iter().any(|c| c == &marker) {
                    let mut merged = found.clone();
                    merged.collections.push(marker.clone());
                    self.save_reference(&merged)?;
                    imported += 1;
                }
                continue;
            }
            r.id = String::new();
            if !r.collections.contains(&marker) {
                r.collections.push(marker.clone());
            }
            self.save_reference(&r)?;
            imported += 1;
        }
        Ok(imported)
    }

    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        let db = self.connection();
        Ok(db.query_row("SELECT value FROM reference_settings WHERE key=?1", params![key], |r| r.get(0)).ok())
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.connection().execute("INSERT INTO reference_settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value", params![key, value])?;
        Ok(())
    }

    pub fn sync_config(&self) -> Result<SyncConfig> {
        Ok(self.setting("sync_config")?.and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_default())
    }

    pub fn save_sync_config(&self, config: &SyncConfig) -> Result<SyncConfig> {
        let mut cfg = config.clone();
        if cfg.last_sync == 0 {
            cfg.last_sync = self.sync_config()?.last_sync;
        }
        self.set_setting("sync_config", &serde_json::to_string(&cfg)?)?;
        Ok(cfg)
    }

    pub fn sync_snapshot(&self) -> Result<String> {
        Ok(reference_ext::library_snapshot(&self.references()?))
    }

    pub fn sync_merge(&self, snapshot: &str) -> Result<usize> {
        let mut local = self.references()?;
        let before = local.len();
        reference_ext::merge_snapshot(&mut local, snapshot)?;
        let mut added = 0;
        for r in &local {
            if r.id.is_empty() || !self.reference_exists(&r.id)? {
                self.save_reference(r)?;
                added += 1;
            }
        }
        Ok(if added == 0 { local.len().saturating_sub(before) } else { added })
    }

    pub fn mark_synced(&self) -> Result<SyncConfig> {
        let mut cfg = self.sync_config()?;
        cfg.last_sync = now();
        self.save_sync_config(&cfg)
    }
}

fn mime_for(path: &str) -> &'static str {
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".pdf") {
        "application/pdf"
    } else if lower.ends_with(".epub") {
        "application/epub+zip"
    } else if lower.ends_with(".md") {
        "text/markdown"
    } else if lower.ends_with(".html") || lower.ends_with(".htm") {
        "text/html"
    } else {
        "application/octet-stream"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("index.sqlite")).unwrap();
        (dir, store)
    }

    fn save(store: &Store, title: &str) -> Reference {
        store.save_reference(&Reference { title: title.into(), authors: vec!["Alice Smith".into()], tags: vec!["NLP".into()], ..Default::default() }).unwrap()
    }

    #[test]
    fn connector_saves_page_reference_with_metadata() {
        let (_dir, store) = test_store();
        let r = Reference { kind: "web".into(), title: "Clipper Page".into(), url: "https://example.com/p".into(), authors: vec!["Alice Smith".into()], summary: "Excerpt".into(), tags: vec!["Connector".into()], ..Default::default() };
        let saved = store.save_reference(&r).unwrap();
        assert_eq!(saved.kind, "web");
        assert!(saved.tags.contains(&"Connector".to_string()));
        assert_eq!(store.search_references(&SearchQuery { tag: "connector".into(), ..Default::default() }).unwrap().len(), 1);
    }

    #[test]
    fn trash_restore_undo_purge_and_batches() {
        let (_dir, store) = test_store();
        let a = save(&store, "Alpha");
        let b = save(&store, "Beta");
        let c = save(&store, "Gamma");
        store.delete_reference(&a.id).unwrap();
        assert_eq!(store.references().unwrap().len(), 2);
        assert_eq!(store.trash().unwrap().len(), 1);
        let restored = store.restore_reference(&a.id).unwrap();
        assert_eq!(restored.id, a.id);
        assert_eq!(store.references().unwrap().len(), 3);
        store.delete_reference(&b.id).unwrap();
        let undone = store.undo_delete().unwrap().unwrap();
        assert_eq!(undone.id, b.id);
        store.batch_delete(&[a.id.clone(), b.id.clone()]).unwrap();
        assert_eq!(store.trash().unwrap().len(), 2);
        store.batch_restore(&[a.id.clone()]).unwrap();
        assert_eq!(store.trash().unwrap().len(), 1);
        let changed = store.batch_add_to_collection(&[a.id.clone(), c.id.clone()], "Lab/Reading").unwrap();
        assert_eq!(changed, 2);
        store.batch_tag(&[a.id.clone()], &["Review".into()]).unwrap();
        let updated = store.find_reference_row_for_test(&a.id);
        assert!(updated.tags.contains(&"review".to_string()));
        store.batch_move_collection(&[a.id.clone()], "Lab/Reading", "Archive").unwrap();
        let moved = store.find_reference_row_for_test(&a.id);
        assert!(moved.collections.contains(&"Archive".to_string()));
        store.batch_remove_from_collection(&[a.id.clone()], "Archive").unwrap();
        assert!(store.find_reference_row_for_test(&a.id).collections.is_empty());
        let purged = store.empty_trash().unwrap();
        assert_eq!(purged, 1);
        assert!(store.trash().unwrap().is_empty());
        store.batch_purge(&[c.id.clone()]).unwrap();
        assert_eq!(store.references().unwrap().len(), 1);
    }

    #[test]
    fn attachments_dedupe_and_relations_and_merge() {
        let (_dir, store) = test_store();
        let a = save(&store, "Alpha");
        let b = save(&store, "Beta");
        let att = Attachment { item_id: a.id.clone(), path: "/tmp/a.pdf".into(), hash: "h1".into(), size: 10, ..Default::default() };
        let first = store.add_attachment(&att).unwrap();
        let again = store.add_attachment(&Attachment { item_id: a.id.clone(), path: "/tmp/b.pdf".into(), hash: "h1".into(), ..Default::default() }).unwrap();
        assert_eq!(first.id, again.id);
        assert_eq!(store.add_attachment(&Attachment { item_id: a.id.clone(), path: "/tmp/c.pdf".into(), ..Default::default() }).unwrap().mime, "application/pdf");
        assert_eq!(store.attachments(&a.id).unwrap().len(), 2);
        store.connection().execute("INSERT INTO reference_attachments(id,item_id,path,hash,created_at) VALUES('dup',?1,'/tmp/a.pdf','h1',1)", params![a.id]).unwrap();
        assert_eq!(store.dedupe_attachments(Some(&a.id)).unwrap(), 1);
        assert_eq!(store.attachments(&a.id).unwrap().len(), 2);
        let keep = store.attachments(&a.id).unwrap().into_iter().find(|x| x.hash == "h1").unwrap();
        store.delete_attachment(&keep.id).unwrap();
        assert_eq!(store.attachments(&a.id).unwrap().len(), 1);

        store.add_relation(&a.id, &b.id).unwrap();
        assert_eq!(store.relations(&a.id).unwrap().len(), 1);
        assert_eq!(store.relations(&b.id).unwrap().len(), 1);
        assert!(store.add_relation(&a.id, &a.id).is_err());
        store.remove_relation(&a.id, &b.id).unwrap();
        assert!(store.relations(&a.id).unwrap().is_empty());

        let mut other = save(&store, "Alpha extended");
        other.tags = vec!["extra".into()];
        other.volume = "9".into();
        other.title = "Alpha".into();
        let other = store.save_reference(&other).unwrap();
        let merged = store.merge_references(&[a.id.clone(), other.id.clone()]).unwrap();
        assert_eq!(merged.id, a.id);
        assert!(merged.tags.contains(&"extra".to_string()));
        assert_eq!(merged.volume, "9");
        assert!(!store.reference_exists(&other.id).unwrap());
    }

    #[test]
    fn saved_searches_tags_autotags_and_groups() {
        let (_dir, store) = test_store();
        let a = save(&store, "Graph Neural Networks");
        let se = store.save_search("GN", "graph", Some("title"), Some("Lab"), Some("nlp")).unwrap();
        assert_eq!(store.saved_searches().unwrap().len(), 1);
        store.delete_saved_search(&se.id).unwrap();
        assert!(store.saved_searches().unwrap().is_empty());

        store.set_tag_color("NLP", "#4b86c5").unwrap();
        let tags = store.tags_info().unwrap();
        let nlp = tags.iter().find(|t| t.tag == "nlp").unwrap();
        assert_eq!(nlp.color, "#4b86c5");
        assert_eq!(nlp.count, 1);

        let rule = store.add_auto_tag_rule("neural", "gnn").unwrap();
        assert_eq!(store.apply_auto_tags().unwrap(), 1);
        assert!(store.find_reference_row_for_test(&a.id).tags.contains(&"gnn".to_string()));
        store.delete_auto_tag_rule(&rule.id).unwrap();
        assert!(store.auto_tag_rules().unwrap().is_empty());

        let group = store.create_group_library("Reading Group").unwrap();
        assert!(group.share_code.len() >= 8);
        assert!(store.group_snapshot(&group.id).unwrap().contains("items"));
        let snap = reference_ext::library_snapshot(&[Reference { title: "Shared Paper".into(), ..Default::default() }]);
        assert_eq!(store.group_import(&group.id, &snap).unwrap(), 1);
        let exported = store.group_snapshot(&group.id).unwrap();
        assert!(exported.contains("Shared Paper"));
        store.delete_group_library(&group.id).unwrap();
        assert!(store.group_libraries().unwrap().is_empty());
    }

    #[test]
    fn search_snapshot_and_sync_settings() {
        let (_dir, store) = test_store();
        let a = save(&store, "A Study of Things");
        let mut b = Reference { title: "Second Paper".into(), authors: vec!["Carol Lee".into()], year: Some(2021), kind: "book".into(), ..Default::default() };
        b = store.save_reference(&b).unwrap();
        store.add_attachment(&Attachment { item_id: a.id.clone(), path: "/tmp/x.pdf".into(), ..Default::default() }).unwrap();
        let found = store.search_references(&SearchQuery { author: "smith".into(), has_attachment: true, ..Default::default() }).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, a.id);
        let found = store.search_references(&SearchQuery { kind: "book".into(), ..Default::default() }).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, b.id);

        let groups = store.duplicate_groups().unwrap();
        assert!(groups.is_empty());

        let snap = store.sync_snapshot().unwrap();
        assert!(snap.contains("A Study of Things"));
        let remote = reference_ext::library_snapshot(&[Reference { title: "Remote Only".into(), ..Default::default() }]);
        assert_eq!(store.sync_merge(&remote).unwrap(), 1);
        let cfg = store.save_sync_config(&SyncConfig { url: "https://dav.example.com/refs".into(), username: "u".into(), password: "p".into(), enabled: true, last_sync: 0 }).unwrap();
        assert_eq!(cfg.url, "https://dav.example.com/refs");
        assert_eq!(store.sync_config().unwrap().username, "u");
        store.mark_synced().unwrap();
        assert!(store.sync_config().unwrap().last_sync > 0);
        let _ = snap;
    }
}

#[cfg(test)]
impl Store {
    fn find_reference_row_for_test(&self, id: &str) -> Reference {
        let db = self.connection();
        let mut stmt = db.prepare(&format!("SELECT {COLS} FROM reference_items WHERE id=?1")).unwrap();
        stmt.query_row(params![id], row).unwrap()
    }
}
