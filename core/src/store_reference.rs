use crate::store::{hash, now, Store};
use anyhow::Result;
use rusqlite::params;
use sag_protocol::reference::Reference;

pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS reference_items(
 id TEXT PRIMARY KEY, kind TEXT NOT NULL DEFAULT '', title TEXT NOT NULL DEFAULT '',
 authors TEXT NOT NULL DEFAULT '[]', year INTEGER, venue TEXT NOT NULL DEFAULT '',
 doi TEXT NOT NULL DEFAULT '', url TEXT NOT NULL DEFAULT '', summary TEXT NOT NULL DEFAULT '',
 title_translated TEXT, summary_translated TEXT,
 tags TEXT NOT NULL DEFAULT '[]', collections TEXT NOT NULL DEFAULT '[]', file_path TEXT, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS reference_items_updated ON reference_items(updated_at DESC);
";
const COLS: &str = "id,kind,title,authors,year,venue,doi,url,summary,title_translated,summary_translated,tags,collections,file_path,created_at,updated_at";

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
        created_at: item.get(14)?,
        updated_at: item.get(15)?,
    })
}

impl Store {
    pub fn references(&self) -> Result<Vec<Reference>> {
        let db = self.connection();
        let mut stmt = db.prepare(&format!("SELECT {COLS} FROM reference_items ORDER BY updated_at DESC"))?;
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
            "INSERT INTO reference_items(id,kind,title,authors,year,venue,doi,url,summary,title_translated,summary_translated,tags,collections,file_path,created_at,updated_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16)
             ON CONFLICT(id) DO UPDATE SET kind=excluded.kind,title=excluded.title,authors=excluded.authors,year=excluded.year,venue=excluded.venue,doi=excluded.doi,url=excluded.url,summary=excluded.summary,title_translated=excluded.title_translated,summary_translated=excluded.summary_translated,tags=excluded.tags,collections=excluded.collections,file_path=excluded.file_path,updated_at=excluded.updated_at",
            params![
                r.id, r.kind, r.title, serde_json::to_string(&r.authors)?, r.year, r.venue, r.doi, r.url,
                r.summary, r.title_translated, r.summary_translated, serde_json::to_string(&r.tags)?, serde_json::to_string(&r.collections)?, r.file_path, r.created_at, r.updated_at
            ],
        )?;
        Ok(r)
    }

    pub fn delete_reference(&self, id: &str) -> Result<()> {
        self.connection().execute("DELETE FROM reference_items WHERE id=?1", params![id])?;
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
}
