use super::*;

fn source(c: &Candidate) -> &str {
    c.source_path.as_deref().unwrap_or(&c.path)
}

impl QuickRanking {
    /// The file order before reranking is the order of first occurrence in
    /// BM25. Map those slots to the new distinct files before slicing a page.
    pub(super) fn rerank(
        &mut self,
        key: &QuickQuery,
        terms: &[String],
        seeds: Vec<Candidate>,
        entries: Vec<Entry>,
        allowed: &impl Fn(&Path, Option<&Path>) -> bool,
        cancel: &tokio_util::sync::CancellationToken,
        documents: &mut HashMap<i64, Option<IndexedSource>>,
    ) -> Result<HashMap<i64, String>> {
        let mut candidates = Vec::with_capacity(seeds.len());
        let mut slots = HashMap::new();
        let mut remaining = HashMap::new();
        let mut chats = HashSet::new();
        for c in &seeds {
            *remaining.entry(c.document_id).or_insert(0usize) += 1;
        }
        for c in seeds {
            anyhow::ensure!(!cancel.is_cancelled(), "已停止");
            if !allowed(Path::new(&c.path), c.source_path.as_deref().map(Path::new)) {
                // A permission-dependent ordering must not enter the shared cache.
                self.sources.clear();
                continue;
            }
            let doc = c.document_id;
            let left = remaining.get_mut(&doc).unwrap();
            *left -= 1;
            if let Some(candidate) = hydrate_candidate(c, documents)? {
                let position = slots.len();
                slots
                    .entry(source(&candidate).to_owned())
                    .or_insert(position);
                if candidate.heading.contains("User · ") {
                    chats.insert(doc);
                }
                candidates.push(candidate);
            } else {
                self.sources.clear();
            }
            if *left == 0 && !chats.contains(&doc) {
                documents.remove(&doc);
            }
        }
        let order = crate::quick_rank::order(&key.query, terms, &candidates);
        let mut seen = HashSet::new();
        let unique: Vec<_> = order
            .into_iter()
            .filter(|&i| seen.insert(source(&candidates[i])))
            .collect();
        // If the source changes before a cached page is opened, its name
        // can still match. Keep that fallback paired with the reordered file.
        let mut names: HashMap<_, _> = entries
            .into_iter()
            .filter(|entry| slots.contains_key(&entry.path))
            .map(|entry| (entry.path.clone(), entry))
            .collect();
        let mut prepared = HashMap::new();
        for (slot, entry) in &mut self.rows {
            let Some(old) = slot else { continue };
            let Some(&pos) = slots.get(source(old)) else {
                continue;
            };
            let hit = &mut candidates[unique[pos]];
            *entry = names.remove(source(hit));
            prepared.insert(hit.id, std::mem::take(&mut hit.content));
            *slot = Some(hit.clone());
        }
        Ok(prepared)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::tests::setup;

    #[test]
    fn quick_ranking_can_promote_a_matching_section_heading() {
        let (_temp, store, root) = setup();
        let path = root.join("document.md");
        let query = "知识库备份";
        fs::write(
            &path,
            format!(
                "{}{query}{}",
                "text ".repeat(10),
                " more contents ".repeat(2)
            ),
        )
        .unwrap();
        store
            .index_file(root.to_str().unwrap(), &path, 100)
            .unwrap();
        let mut hit = store.search_files(query, &[], 1).unwrap().remove(0);
        hit.bm25 = -1.;
        let mut passages = vec![hit; 5];
        let terms = vec!["知识库".to_owned(), "备份".to_owned()];
        assert_eq!(
            crate::quick_rank::order(query, &terms, &passages),
            [0, 1, 2, 3, 4]
        );
        passages[1].heading = "入门 / 示例 / 知识库备份".to_owned();
        assert_eq!(
            crate::quick_rank::order(query, &terms, &passages),
            [1, 0, 2, 3, 4]
        );
    }

    #[test]
    fn quick_ranking_preserves_unique_files_across_pages_and_respects_access() {
        let (_temp, store, root) = setup();
        let term = "supplychain";
        for i in 0..31 {
            let path = root.join(format!("report-{i}.md"));
            fs::write(
                &path,
                format!(
                    "# Research\n\n## Chapter {i}\n\n{term} update.\n\n{}",
                    "Monthly supplychain report. ".repeat(8)
                ),
            )
            .unwrap();
            store
                .index_file(root.to_str().unwrap(), &path, 100)
                .unwrap();
        }
        let cancel = tokio_util::sync::CancellationToken::new();
        let ids = |page: usize, size: usize, denied: &Path| {
            let (out, _) = store
                .quick_search_checked(term, &[], &[], page, size, &cancel, |p, _| p != denied)
                .unwrap();
            out.hits
                .into_iter()
                .map(|hit| {
                    let QuickSearchHit::Candidate(c) = hit else {
                        panic!("expected passage");
                    };
                    assert!(c.content.contains(term));
                    assert!(c.heading.contains("Chapter"));
                    c.path
                })
                .collect::<Vec<_>>()
        };
        let allowed = Path::new("");
        let all = ids(1, 100, allowed);
        assert_eq!(all.iter().collect::<HashSet<_>>().len(), 31);
        assert_eq!(
            (1..=5)
                .flat_map(|page| ids(page, 7, allowed))
                .collect::<Vec<_>>(),
            all
        );
        let denied = Path::new(&all[0]);
        assert!(!ids(1, 100, denied).contains(&all[0]));
        assert!(!ids(1, 99, denied).contains(&all[0]));
        assert_eq!(ids(1, 99, allowed), all);
        assert!(store.query_cache.lock().unwrap().quick.values().all(|r| r
            .rows
            .iter()
            .all(|(c, _)| c.as_ref().unwrap().content.is_empty())));
    }
}
