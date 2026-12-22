use crate::store::{hash, now, Store};
use anyhow::Result;
use rusqlite::params;
use sag_protocol::reference::{Annotation, Collection, ItemNote, Reference};

pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS reference_items(
 id TEXT PRIMARY KEY, kind TEXT NOT NULL DEFAULT '', title TEXT NOT NULL DEFAULT '',
 authors TEXT NOT NULL DEFAULT '[]', year INTEGER, venue TEXT NOT NULL DEFAULT '',
 doi TEXT NOT NULL DEFAULT '', url TEXT NOT NULL DEFAULT '', summary TEXT NOT NULL DEFAULT '',
 title_translated TEXT, summary_translated TEXT,
 tags TEXT NOT NULL DEFAULT '[]', collections TEXT NOT NULL DEFAULT '[]', file_path TEXT,
 volume TEXT NOT NULL DEFAULT '', issue TEXT NOT NULL DEFAULT '', pages TEXT NOT NULL DEFAULT '',
 publisher TEXT NOT NULL DEFAULT '', isbn TEXT NOT NULL DEFAULT '', language TEXT NOT NULL DEFAULT '', extra TEXT NOT NULL DEFAULT '',
 created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS reference_items_updated ON reference_items(updated_at DESC);
CREATE TABLE IF NOT EXISTS reference_collections(
 id TEXT PRIMARY KEY, name TEXT NOT NULL, parent TEXT, sort INTEGER NOT NULL DEFAULT 0, created_at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS reference_item_notes(
 id TEXT PRIMARY KEY, item_id TEXT NOT NULL, title TEXT NOT NULL DEFAULT '', content TEXT NOT NULL DEFAULT '', created_at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS reference_annotations(
 id TEXT PRIMARY KEY, item_id TEXT NOT NULL, page INTEGER NOT NULL DEFAULT 0, rect TEXT NOT NULL DEFAULT '',
 text TEXT NOT NULL DEFAULT '', comment TEXT NOT NULL DEFAULT '', color TEXT NOT NULL DEFAULT '', created_at INTEGER NOT NULL);
";
const COLS: &str = "id,kind,title,authors,year,venue,doi,url,summary,title_translated,summary_translated,tags,collections,file_path,volume,issue,pages,publisher,isbn,language,extra,created_at,updated_at";

/// 旧库补齐新增列（全部带默认值，重复执行安全）。
pub(crate) fn migrate(db: &rusqlite::Connection) -> Result<()> {
    for name in ["volume", "issue", "pages", "publisher", "isbn", "language", "extra"] {
        let exists: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('reference_items') WHERE name=?1)",
            params![name], |r| r.get(0),
        )?;
        if !exists {
            db.execute(&format!("ALTER TABLE reference_items ADD COLUMN {name} TEXT NOT NULL DEFAULT ''"), [])?;
        }
    }
    Ok(())
}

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
        deleted_at: None,
        volume: item.get(14)?,
        issue: item.get(15)?,
        pages: item.get(16)?,
        publisher: item.get(17)?,
        isbn: item.get(18)?,
        language: item.get(19)?,
        extra: item.get(20)?,
        created_at: item.get(21)?,
        updated_at: item.get(22)?,
    })
}

impl Store {
    pub fn references(&self) -> Result<Vec<Reference>> {
        let db = self.connection();
        let mut stmt = db.prepare(&format!("SELECT {COLS} FROM reference_items WHERE deleted_at IS NULL ORDER BY updated_at DESC"))?;
        let rows = stmt.query_map([], row)?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn save_reference(&self, input: &Reference) -> Result<Reference> {
        let mut r = input.clone();
        let stamp = now();
        let db = self.connection();
        if r.id.trim().is_empty() {
            if !r.doi.trim().is_empty() {
                let existing: Option<String> = db
                    .query_row("SELECT id FROM reference_items WHERE lower(doi)=lower(?1) LIMIT 1", params![r.doi.trim()], |x| x.get(0))
                    .ok();
                if let Some(id) = existing {
                    r.id = id;
                }
            }
            if r.id.is_empty() {
                r.id = hash(format!("{}\n{}\n{}", r.doi.trim(), r.title.trim(), stamp).as_bytes());
            }
        }
        if r.created_at == 0 {
            r.created_at = stamp;
        }
        r.updated_at = stamp;
        db.execute(
            "INSERT INTO reference_items(id,kind,title,authors,year,venue,doi,url,summary,title_translated,summary_translated,tags,collections,file_path,volume,issue,pages,publisher,isbn,language,extra,created_at,updated_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23)
             ON CONFLICT(id) DO UPDATE SET kind=excluded.kind,title=excluded.title,authors=excluded.authors,year=excluded.year,venue=excluded.venue,doi=excluded.doi,url=excluded.url,summary=excluded.summary,title_translated=excluded.title_translated,summary_translated=excluded.summary_translated,tags=excluded.tags,collections=excluded.collections,file_path=excluded.file_path,volume=excluded.volume,issue=excluded.issue,pages=excluded.pages,publisher=excluded.publisher,isbn=excluded.isbn,language=excluded.language,extra=excluded.extra,updated_at=excluded.updated_at",
            params![
                r.id, r.kind, r.title, serde_json::to_string(&r.authors)?, r.year, r.venue, r.doi, r.url,
                r.summary, r.title_translated, r.summary_translated, serde_json::to_string(&r.tags)?, serde_json::to_string(&r.collections)?, r.file_path,
                r.volume, r.issue, r.pages, r.publisher, r.isbn, r.language, r.extra, r.created_at, r.updated_at
            ],
        )?;
        drop(db);
        self.index_reference(&r)?;
        Ok(r)
    }

    pub fn delete_reference(&self, id: &str) -> Result<()> {
        self.connection().execute("UPDATE reference_items SET deleted_at=?1 WHERE id=?2", params![now(), id])?;
        Ok(())
    }

    pub fn import_bibtex(&self, text: &str) -> Result<Vec<Reference>> {
        let mut saved = Vec::new();
        for reference in parse_bibtex(text) {
            saved.push(self.save_reference(&reference)?);
        }
        Ok(saved)
    }

    pub fn import_ris(&self, text: &str) -> Result<Vec<Reference>> {
        let mut saved = Vec::new();
        for reference in parse_ris(text) {
            saved.push(self.save_reference(&reference)?);
        }
        Ok(saved)
    }

    pub fn import_csl(&self, text: &str) -> Result<Vec<Reference>> {
        let mut saved = Vec::new();
        for reference in parse_csl(text) {
            saved.push(self.save_reference(&reference)?);
        }
        Ok(saved)
    }

    pub fn collections(&self) -> Result<Vec<Collection>> {
        let db = self.connection();
        let mut stmt = db.prepare("SELECT id,name,parent,sort FROM reference_collections ORDER BY sort, name")?;
        let rows = stmt
            .query_map([], |r| Ok(Collection { id: r.get(0)?, name: r.get(1)?, parent: r.get(2)?, sort: r.get(3)? }))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn create_collection(&self, name: &str, parent: Option<&str>) -> Result<Collection> {
        let name = name.trim();
        anyhow::ensure!(!name.is_empty(), "集合名不能为空");
        if let Some(parent_id) = parent {
            let exists: bool = self.connection().query_row(
                "SELECT EXISTS(SELECT 1 FROM reference_collections WHERE id=?1)", params![parent_id], |r| r.get(0),
            )?;
            anyhow::ensure!(exists, "父集合不存在：{parent_id}");
        }
        let stamp = now();
        let id = hash(format!("collection\n{name}\n{}\n{stamp}", parent.unwrap_or("")).as_bytes());
        let sort: i64 = self.connection().query_row(
            "SELECT COALESCE(MAX(sort),-1)+1 FROM reference_collections WHERE IFNULL(parent,'')=IFNULL(?1,'')",
            params![parent], |r| r.get(0),
        )?;
        self.connection().execute(
            "INSERT INTO reference_collections(id,name,parent,sort,created_at) VALUES(?1,?2,?3,?4,?5)",
            params![id, name, parent, sort, stamp],
        )?;
        Ok(Collection { id, name: name.to_string(), parent: parent.map(str::to_string), sort })
    }

    pub fn rename_collection(&self, id: &str, name: &str) -> Result<Collection> {
        let name = name.trim();
        anyhow::ensure!(!name.is_empty(), "集合名不能为空");
        let changed = self.connection().execute("UPDATE reference_collections SET name=?1 WHERE id=?2", params![name, id])?;
        anyhow::ensure!(changed > 0, "集合不存在：{id}");
        self.collections()?.into_iter().find(|c| c.id == id).ok_or_else(|| anyhow::anyhow!("集合不存在：{id}"))
    }

    pub fn delete_collection(&self, id: &str) -> Result<()> {
        let db = self.connection();
        let parent: Option<String> = db.query_row("SELECT parent FROM reference_collections WHERE id=?1", params![id], |r| r.get(0)).ok();
        db.execute("UPDATE reference_collections SET parent=?1 WHERE parent=?2", params![parent, id])?;
        db.execute("DELETE FROM reference_collections WHERE id=?1", params![id])?;
        Ok(())
    }

    pub fn reorder_collection(&self, id: &str, sort: i64) -> Result<()> {
        let changed = self.connection().execute("UPDATE reference_collections SET sort=?1 WHERE id=?2", params![sort, id])?;
        anyhow::ensure!(changed > 0, "集合不存在：{id}");
        Ok(())
    }

    pub fn item_notes(&self, item_id: &str) -> Result<Vec<ItemNote>> {
        let db = self.connection();
        let mut stmt = db.prepare("SELECT id,item_id,title,content,created_at FROM reference_item_notes WHERE item_id=?1 ORDER BY created_at, id")?;
        let rows = stmt
            .query_map(params![item_id], |r| Ok(ItemNote { id: r.get(0)?, item_id: r.get(1)?, title: r.get(2)?, content: r.get(3)?, created_at: r.get(4)? }))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn attach_item_note(&self, item_id: &str, title: &str, content: &str) -> Result<ItemNote> {
        anyhow::ensure!(!item_id.trim().is_empty(), "缺少文献 id");
        let stamp = now();
        let title = if title.trim().is_empty() { "笔记" } else { title.trim() };
        let id = hash(format!("note\n{item_id}\n{title}\n{stamp}").as_bytes());
        self.connection().execute(
            "INSERT INTO reference_item_notes(id,item_id,title,content,created_at) VALUES(?1,?2,?3,?4,?5)",
            params![id, item_id, title, content, stamp],
        )?;
        Ok(ItemNote { id, item_id: item_id.to_string(), title: title.to_string(), content: content.to_string(), created_at: stamp })
    }

    pub fn detach_item_note(&self, id: &str) -> Result<()> {
        self.connection().execute("DELETE FROM reference_item_notes WHERE id=?1", params![id])?;
        Ok(())
    }

    pub fn annotations(&self, item_id: &str) -> Result<Vec<Annotation>> {
        let db = self.connection();
        let mut stmt = db.prepare("SELECT id,item_id,page,rect,text,comment,color,created_at FROM reference_annotations WHERE item_id=?1 ORDER BY page, created_at, id")?;
        let rows = stmt
            .query_map(params![item_id], |r| Ok(Annotation { id: r.get(0)?, item_id: r.get(1)?, page: r.get(2)?, rect: r.get(3)?, text: r.get(4)?, comment: r.get(5)?, color: r.get(6)?, created_at: r.get(7)? }))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn add_annotation(&self, input: &Annotation) -> Result<Annotation> {
        anyhow::ensure!(!input.item_id.trim().is_empty(), "缺少文献 id");
        let mut a = input.clone();
        let stamp = now();
        if a.id.trim().is_empty() {
            a.id = hash(format!("annotation\n{}\n{}\n{}\n{stamp}", a.item_id, a.page, a.rect).as_bytes());
        }
        if a.created_at == 0 {
            a.created_at = stamp;
        }
        self.connection().execute(
            "INSERT INTO reference_annotations(id,item_id,page,rect,text,comment,color,created_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
            params![a.id, a.item_id, a.page, a.rect, a.text, a.comment, a.color, a.created_at],
        )?;
        Ok(a)
    }

    pub fn delete_annotation(&self, id: &str) -> Result<()> {
        self.connection().execute("DELETE FROM reference_annotations WHERE id=?1", params![id])?;
        Ok(())
    }
}

/// RIS 导入：按 `TAG  - value` 行解析，`ER` 结束一个条目。
pub(crate) fn parse_ris(text: &str) -> Vec<Reference> {
    let mut out = Vec::new();
    let mut r = Reference::default();
    let mut started = false;
    for raw in text.lines() {
        let line = raw.trim_end_matches(['\r', '\n']);
        let (tag, value) = match line.find("  - ").or_else(|| line.find(" - ")) {
            Some(i) => {
                let sep = if line[i..].starts_with("  - ") { 4 } else { 3 };
                (line[..i].trim(), line[i + sep..].trim())
            }
            None => continue,
        };
        match tag {
            "TY" => {
                r.kind = match value {
                    "JOUR" | "EJOUR" | "MGZN" => "article",
                    "BOOK" => "book",
                    "CHAP" => "incollection",
                    "CONF" | "CPAPER" => "inproceedings",
                    "THES" => "thesis",
                    "RPRT" => "report",
                    _ => "misc",
                }
                .to_string();
                started = true;
            }
            "TI" | "T1" => r.title = value.to_string(),
            "AU" | "A1" => r.authors.push(value.to_string()),
            "PY" | "Y1" => {
                let digits: String = value.chars().take_while(|c| c.is_ascii_digit()).collect();
                if let Ok(y) = digits.parse::<i32>() {
                    r.year = Some(y);
                }
            }
            "JO" | "JF" | "T2" | "JA" => {
                if r.venue.is_empty() {
                    r.venue = value.to_string();
                }
            }
            "DO" => r.doi = value.to_string(),
            "UR" | "L2" => {
                if r.url.is_empty() {
                    r.url = value.to_string();
                }
            }
            "AB" | "N2" => r.summary = value.to_string(),
            "KW" => r.tags.push(value.to_string()),
            "ER" => {
                if started || !r.title.is_empty() {
                    out.push(std::mem::take(&mut r));
                }
                started = false;
            }
            _ => {}
        }
    }
    if started || !r.title.is_empty() {
        out.push(r);
    }
    out
}

/// CSL-JSON 导入：数组形式的标准 CSL 条目。
pub(crate) fn parse_csl(text: &str) -> Vec<Reference> {
    let list: Vec<serde_json::Value> = serde_json::from_str(text).unwrap_or_default();
    list.into_iter()
        .filter_map(|v| {
            let s = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").trim().to_string();
            let title = s("title");
            let doi = {
                let d = s("DOI");
                if d.is_empty() { s("doi") } else { d }
            };
            if title.is_empty() && doi.is_empty() {
                return None;
            }
            let authors = v
                .get("author")
                .and_then(|a| a.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|a| {
                            let lit = a.get("literal").and_then(|x| x.as_str()).unwrap_or("").trim();
                            if !lit.is_empty() {
                                return Some(lit.to_string());
                            }
                            let given = a.get("given").and_then(|x| x.as_str()).unwrap_or("").trim();
                            let family = a.get("family").and_then(|x| x.as_str()).unwrap_or("").trim();
                            let name = [given, family].iter().filter(|x| !x.is_empty()).cloned().collect::<Vec<_>>().join(" ");
                            (!name.is_empty()).then_some(name)
                        })
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            let year = v
                .get("issued")
                .and_then(|x| x.get("date-parts"))
                .and_then(|x| x.get(0))
                .and_then(|x| x.get(0))
                .and_then(|x| x.as_i64())
                .map(|y| y as i32)
                .or_else(|| {
                    let raw: String = s("year").chars().take_while(|c| c.is_ascii_digit()).collect();
                    raw.parse::<i32>().ok()
                });
            let venue = {
                let c = s("container-title");
                if c.is_empty() { s("publisher") } else { c }
            };
            let tags = v.get("keyword").and_then(|x| x.as_str()).map(|k| k.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()).unwrap_or_default();
            Some(Reference { kind: s("type"), title, authors, year, venue, doi, url: s("URL"), summary: s("abstract"), tags, ..Default::default() })
        })
        .collect()
}

pub(crate) fn parse_bibtex(text: &str) -> Vec<Reference> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] != '@' {
            i += 1;
            continue;
        }
        let mut j = i + 1;
        while j < chars.len() && (chars[j].is_alphanumeric() || chars[j] == '_') {
            j += 1;
        }
        let kind: String = chars[i + 1..j].iter().collect::<String>().to_lowercase();
        if j >= chars.len() || (chars[j] != '{' && chars[j] != '(') {
            i = j;
            continue;
        }
        let opener = chars[j];
        let closer = if opener == '{' { '}' } else { ')' };
        let start = j + 1;
        let mut depth = 1;
        let mut k = start;
        while k < chars.len() && depth > 0 {
            if chars[k] == opener {
                depth += 1;
            } else if chars[k] == closer {
                depth -= 1;
            }
            k += 1;
        }
        let end = if depth == 0 { k - 1 } else { chars.len() };
        let body: String = chars[start..end].iter().collect();
        if kind != "comment" && kind != "string" && kind != "preamble" {
            if let Some(reference) = bibtex_entry(&kind, &body) {
                out.push(reference);
            }
        }
        i = k.max(i + 1);
    }
    out
}

fn bibtex_entry(kind: &str, body: &str) -> Option<Reference> {
    let chars: Vec<char> = body.chars().collect();
    let mut i = 0;
    let mut depth = 0;
    while i < chars.len() {
        if chars[i] == '{' {
            depth += 1;
        } else if chars[i] == '}' {
            depth -= 1;
        } else if chars[i] == ',' && depth == 0 {
            i += 1;
            break;
        }
        i += 1;
    }
    let mut fields: Vec<(String, String)> = Vec::new();
    while i < chars.len() {
        while i < chars.len() && (chars[i].is_whitespace() || chars[i] == ',') {
            i += 1;
        }
        if i >= chars.len() {
            break;
        }
        let name_start = i;
        while i < chars.len() && chars[i] != '=' && chars[i] != ',' {
            i += 1;
        }
        let name: String = chars[name_start..i].iter().collect::<String>().trim().to_lowercase();
        if i >= chars.len() || chars[i] != '=' {
            continue;
        }
        i += 1;
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        if i >= chars.len() {
            break;
        }
        let value = if chars[i] == '{' {
            let mut d = 1;
            let start = i + 1;
            i += 1;
            while i < chars.len() && d > 0 {
                if chars[i] == '{' {
                    d += 1;
                } else if chars[i] == '}' {
                    d -= 1;
                }
                i += 1;
            }
            chars[start..if d == 0 && i > start { i - 1 } else { i }].iter().collect::<String>()
        } else if chars[i] == '"' {
            let start = i + 1;
            i += 1;
            while i < chars.len() && chars[i] != '"' {
                i += 1;
            }
            chars[start..i].iter().collect::<String>()
        } else {
            let start = i;
            while i < chars.len() && chars[i] != ',' && chars[i] != '}' {
                i += 1;
            }
            chars[start..i].iter().collect::<String>().trim().to_string()
        };
        if !name.is_empty() {
            fields.push((name, value.trim().to_string()));
        }
    }
    let get = |n: &str| fields.iter().find(|(k, _)| k == n).map(|(_, v)| v.clone()).unwrap_or_default();
    let title = get("title");
    let doi = get("doi");
    let url = get("url");
    if title.is_empty() && doi.is_empty() && url.is_empty() {
        return None;
    }
    let authors = get("author")
        .split(" and ")
        .map(|s| s.trim().trim_matches('{').trim_matches('}').to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let digits: String = get("year").chars().filter(|c| c.is_ascii_digit()).collect();
    let year = digits.get(..4).and_then(|y| y.parse::<i32>().ok());
    let venue = [get("journal"), get("booktitle"), get("publisher")].into_iter().find(|v| !v.is_empty()).unwrap_or_default();
    let tags = get("keywords")
        .split(|c| c == ';' || c == ',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    Some(Reference {
        kind: kind.to_string(),
        title,
        authors,
        year,
        venue,
        doi,
        url,
        summary: get("abstract"),
        tags,
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bibtex_entries() {
        let text = r#"@article{smith2024,
  title = {A Study of Things},
  author = {Alice Smith and Bob Jones},
  journal = {Journal of Tests},
  year = {2024},
  doi = {10.1000/abc},
  abstract = {Some summary}
}
@book{lee2020, title="Book Two", author="Lee", year=2020}"#;
        let parsed = parse_bibtex(text);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].title, "A Study of Things");
        assert_eq!(parsed[0].authors, vec!["Alice Smith", "Bob Jones"]);
        assert_eq!(parsed[0].venue, "Journal of Tests");
        assert_eq!(parsed[0].year, Some(2024));
        assert_eq!(parsed[0].doi, "10.1000/abc");
        assert_eq!(parsed[1].kind, "book");
        assert_eq!(parsed[1].title, "Book Two");
        assert_eq!(parsed[1].year, Some(2020));
    }

    #[test]
    fn parses_ris_entries() {
        let text = "TY  - JOUR\nTI  - A Study of Things\nAU  - Alice Smith\nAU  - Bob Jones\nPY  - 2024///01//\nJO  - Journal of Tests\nDO  - 10.1000/abc\nKW  - alpha\nER  - \nTY  - BOOK\nTI  - Book Two\nER  - \n";
        let parsed = parse_ris(text);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].kind, "article");
        assert_eq!(parsed[0].title, "A Study of Things");
        assert_eq!(parsed[0].authors, vec!["Alice Smith", "Bob Jones"]);
        assert_eq!(parsed[0].year, Some(2024));
        assert_eq!(parsed[0].venue, "Journal of Tests");
        assert_eq!(parsed[0].doi, "10.1000/abc");
        assert_eq!(parsed[0].tags, vec!["alpha"]);
        assert_eq!(parsed[1].kind, "book");
        assert_eq!(parsed[1].title, "Book Two");
    }

    #[test]
    fn parses_csl_entries() {
        let text = r#"[{"type":"article-journal","title":"A Study","author":[{"family":"Smith","given":"Alice"},{"literal":"Consortium"}],"issued":{"date-parts":[[2024]]},"DOI":"10.1/x","container-title":"J","keyword":"a, b"},{"title":""}]"#;
        let parsed = parse_csl(text);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].kind, "article-journal");
        assert_eq!(parsed[0].title, "A Study");
        assert_eq!(parsed[0].authors, vec!["Alice Smith", "Consortium"]);
        assert_eq!(parsed[0].year, Some(2024));
        assert_eq!(parsed[0].venue, "J");
        assert_eq!(parsed[0].doi, "10.1/x");
        assert_eq!(parsed[0].tags, vec!["a", "b"]);
    }

    fn test_store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("index.sqlite")).unwrap();
        (dir, store)
    }

    #[test]
    fn collection_crud_empty_rename_nested_reorder() {
        let (_dir, store) = test_store();
        assert!(store.create_collection("   ", None).is_err());
        let inbox = store.create_collection(" 收件箱 ", None).unwrap();
        assert_eq!(inbox.name, "收件箱");
        let empty = store.create_collection("空集合", None).unwrap();
        let methods = store.create_collection("方法", Some(&inbox.id)).unwrap();
        let experiments = store.create_collection("实验", Some(&inbox.id)).unwrap();
        let nested = store.create_collection("实验", Some(&methods.id)).unwrap();
        assert_ne!(nested.id, experiments.id);
        assert_eq!(nested.parent.as_deref(), Some(methods.id.as_str()));
        assert!(store.create_collection("孤儿", Some("missing")).is_err());
        let renamed = store.rename_collection(&methods.id, "方法学").unwrap();
        assert_eq!(renamed.name, "方法学");
        assert!(store.rename_collection(&methods.id, "").is_err());
        store.reorder_collection(&empty.id, 9).unwrap();
        let all = store.collections().unwrap();
        let find = |id: &str| all.iter().find(|c| c.id == id).unwrap();
        assert_eq!(find(&empty.id).sort, 9);
        assert_eq!(find(&nested.id).parent.as_deref(), Some(methods.id.as_str()));
        assert_eq!(find(&renamed.id).parent.as_deref(), Some(inbox.id.as_str()));
        store.delete_collection(&methods.id).unwrap();
        let after = store.collections().unwrap();
        assert!(!after.iter().any(|c| c.id == methods.id));
        assert_eq!(after.iter().find(|c| c.id == nested.id).unwrap().parent.as_deref(), Some(inbox.id.as_str()));
        assert!(after.iter().any(|c| c.id == empty.id));
    }

    #[test]
    fn item_note_attach_list_detach() {
        let (_dir, store) = test_store();
        let saved = store.save_reference(&Reference { title: "论文一".into(), ..Default::default() }).unwrap();
        assert!(store.attach_item_note(" ", "x", "y").is_err());
        let first = store.attach_item_note(&saved.id, " 想法 ", "第一条笔记").unwrap();
        assert_eq!(first.title, "想法");
        let second = store.attach_item_note(&saved.id, "   ", "第二条笔记").unwrap();
        assert_eq!(second.title, "笔记");
        let notes = store.item_notes(&saved.id).unwrap();
        assert_eq!(notes.len(), 2);
        assert!(notes.iter().any(|n| n.content == "第一条笔记"));
        store.detach_item_note(&first.id).unwrap();
        let left = store.item_notes(&saved.id).unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].id, second.id);
        assert!(store.item_notes("missing").unwrap().is_empty());
    }

    #[test]
    fn pdf_annotations_store_list_delete() {
        let (_dir, store) = test_store();
        let saved = store.save_reference(&Reference { title: "PDF 论文".into(), ..Default::default() }).unwrap();
        assert!(store.add_annotation(&Annotation::default()).is_err());
        let highlight = store.add_annotation(&Annotation {
            item_id: saved.id.clone(), page: 3, rect: "10,20,30,40".into(), text: "引用片段".into(),
            comment: "我的批注".into(), color: "yellow".into(), ..Default::default()
        }).unwrap();
        assert!(!highlight.id.is_empty());
        assert_eq!(highlight.page, 3);
        store.add_annotation(&Annotation { item_id: saved.id.clone(), page: 1, rect: "1,2,3,4".into(), text: "前言".into(), ..Default::default() }).unwrap();
        let list = store.annotations(&saved.id).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].page, 1);
        assert_eq!(list[1].comment, "我的批注");
        store.delete_annotation(&highlight.id).unwrap();
        let rest = store.annotations(&saved.id).unwrap();
        assert_eq!(rest.len(), 1);
        assert_eq!(rest[0].text, "前言");
    }
}
