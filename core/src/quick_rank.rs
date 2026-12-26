use crate::types::Candidate;
use regex::Regex;
use std::{collections::HashSet, path::Path, sync::LazyLock};
use unicode_casefold::UnicodeCaseFold;
use unicode_normalization::UnicodeNormalization;

// V17-33 LambdaMART. Each tree has six splits followed by seven f64 leaves.
// A split stores the feature (u8), two child indices (i8), and an f64 threshold.
// All floats are little-endian. LightGBM encodes leaf i as -(i+1).
const NODE_BYTES: usize = 3 + 8;
const TREE_BYTES: usize = 6 * NODE_BYTES + 7 * 8;
const MODEL: &[u8; 90 * TREE_BYTES] = include_bytes!("../assets/quick-rank-v17.bin");

static GENERIC: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r"^(?:(?:readme|default|index|untitled|image|screenshot|doc|document|copy|新建文档|未命名|文档|截图|副本)[0-9]*|[0-9a-f]{12,}|[0-9]+)$"
).unwrap()
});

fn predict(features: &[f64; 33]) -> f64 {
    MODEL
        .chunks_exact(TREE_BYTES)
        .map(|tree| {
            let (nodes, leaves) = tree.split_at(6 * NODE_BYTES);
            let (nodes, _) = nodes.as_chunks::<NODE_BYTES>();
            let (leaves, _) = leaves.as_chunks::<8>();
            let mut node = 0i8;
            while node >= 0 {
                let [feature, left, right, threshold @ ..] = nodes[node as usize];
                // Training and reference prediction use float32 feature matrices.
                let x = features[feature as usize] as f32;
                node = if f64::from(x) <= f64::from_le_bytes(threshold) {
                    left as i8
                } else {
                    right as i8
                };
            }
            f64::from_le_bytes(leaves[(!node) as usize])
        })
        .sum()
}

fn compact(s: &str) -> String {
    s.nfkc()
        .case_fold()
        .filter(|c| c.is_ascii_alphanumeric() || ('一'..='鿿').contains(c))
        .collect()
}

fn bigrams(s: &str) -> HashSet<(char, char)> {
    s.chars().zip(s.chars().skip(1)).collect()
}

fn coverage(a: &HashSet<(char, char)>, b: &HashSet<(char, char)>) -> f64 {
    a.intersection(b).count() as f64 / a.len().max(1) as f64
}

struct Passage {
    stem: String,
    body: String,
    clean: String,
    raw_folded: String,
}

fn features(query: &str, words: &[String], candidates: &[Candidate]) -> Vec<[f64; 33]> {
    let text = compact(query);
    let grams = bigrams(&text);
    let mut seen = HashSet::new();
    let phrases: Vec<_> = words
        .iter()
        .map(|w| compact(w))
        .filter(|w| !w.is_empty() && seen.insert(w.clone()))
        .collect();
    let pairs: Vec<_> = phrases.windows(2).map(|p| p.concat()).collect();
    let n = words.len().max(1) as f64;
    let count = phrases.len().max(1) as f64;
    let rows: Vec<_> = candidates
        .iter()
        .map(|c| {
            let name = Path::new(&c.title)
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy();
            let body = c.content.nfkc().case_fold().collect::<String>();
            Passage {
                stem: name.nfkc().case_fold().collect(),
                clean: compact(&body),
                raw_folded: c.content.case_fold().collect(),
                body,
            }
        })
        .collect();
    let weight = |hits: usize| 1.0 + ((rows.len() + 1) as f64 / (hits + 1) as f64).ln();
    let weights: Vec<_> = words
        .iter()
        .map(|w| {
            weight(
                rows.iter()
                    .filter(|r| r.body.contains(w) || r.stem.contains(w))
                    .count(),
            )
        })
        .collect();
    let total = weights.iter().sum::<f64>().max(1.);
    let rare = weights.iter().filter(|&&v| v > 1.8).count().max(1) as f64;
    let gram_weights: Vec<_> = grams
        .iter()
        .map(|&(a, b)| {
            let g = String::from_iter([a, b]);
            let w = weight(rows.iter().filter(|r| r.clean.contains(&g)).count());
            (g, w)
        })
        .collect();
    let gram_total = gram_weights.iter().map(|(_, w)| w).sum::<f64>().max(1.);
    let best = (-candidates[0].bm25).max(1e-10);
    rows.iter()
        .enumerate()
        .map(|(j, r)| {
            let c = &candidates[j];
            let score = -c.bm25;
            let name = compact(&r.stem);
            let specific = !name.is_empty() && !GENERIC.is_match(&name);
            let name_len = r.stem.chars().count();
            let mut x = [0.; 33];
            x[0] = score;
            x[1] = j as f64;
            x[2] = score / best;
            if j > 0 {
                x[3] = (-candidates[j - 1].bm25 - score) / best;
            }
            if let Some(next) = candidates.get(j + 1) {
                x[4] = (score + next.bm25) / best;
            }
            x[5] = text.chars().count() as f64;
            let mut previous = None;
            let mut ordered = 0;
            for (w, &weight) in words.iter().zip(&weights) {
                let pos = r.body.find(w);
                let title = r.stem.contains(w);
                if let Some(at) = pos {
                    x[6] += 1.;
                    if let Some(left) = previous {
                        if at > left && r.body[left..at].chars().take(33).count() <= 32 {
                            ordered += 1;
                        }
                    }
                    previous = Some(at);
                    x[15] += r.body.matches(w).take(5).count() as f64;
                }
                if title {
                    x[7] += 1.;
                    x[12] += w.chars().count() as f64;
                }
                if title || pos.is_some() {
                    x[8] += weight;
                    x[9] += f64::from(weight > 1.8);
                }
            }
            x[6] /= n;
            x[7] /= n;
            x[8] /= total;
            x[9] /= rare;
            x[10] = f64::from(r.clean.contains(&text));
            x[11] = ordered as f64 / (n - 1.).max(1.);
            x[12] /= name_len.max(1) as f64;
            x[13] = r.body.chars().count() as f64;
            x[14] = name_len as f64;
            x[15] /= n;
            x[16] = f64::from(!name.is_empty() && text.contains(&name));
            x[17] = coverage(&bigrams(&name), &grams);
            let prefix: String = r.clean.chars().take(48).collect();
            x[18] = phrases.iter().filter(|w| prefix.contains(*w)).count() as f64 / count;
            if let Some(at) = phrases.iter().filter_map(|w| r.clean.find(w)).min() {
                x[19] = 1. / (1 + r.clean[..at].chars().count()) as f64;
            }
            x[20] = pairs.iter().filter(|p| r.clean.contains(*p)).count() as f64
                / pairs.len().max(1) as f64;
            x[21] = gram_weights
                .iter()
                .filter(|(g, _)| r.clean.contains(g))
                .map(|(_, w)| w)
                .sum::<f64>()
                / gram_total;
            x[24] = name.chars().filter(char::is_ascii_digit).count() as f64
                / name.chars().count().max(1) as f64;
            let chain: Vec<_> = c.heading.split(" / ").map(compact).collect();
            let current = &chain[chain.len() - 1];
            if !c.heading.is_empty() {
                let section = bigrams(current);
                x[25] = chain.len() as f64;
                x[28] = coverage(&grams, &section);
                x[29] = f64::from(!text.is_empty() && current.contains(&text));
                x[31] = coverage(&section, &grams);
            }
            for w in &phrases {
                let absent = !r.raw_folded.contains(w);
                if specific && name.contains(w) {
                    x[22] += 1.;
                    x[23] += f64::from(absent);
                }
                let top = chain.len() > 1 && chain[0].contains(w);
                let parent = chain.len() > 2 && chain[chain.len() - 2].contains(w);
                x[26] += f64::from(top);
                x[27] += f64::from(parent);
                if top || parent || current.contains(w) {
                    x[30] += 1.;
                    x[32] += f64::from(absent);
                }
            }
            for i in [22, 23, 26, 27, 30, 32] {
                x[i] /= count;
            }
            x
        })
        .collect()
}

pub(crate) fn order(query: &str, words: &[String], candidates: &[Candidate]) -> Vec<usize> {
    let mut indices: Vec<_> = (0..candidates.len()).collect();
    if candidates.len() > 1 {
        let scores: Vec<_> = features(query, words, candidates)
            .iter()
            .enumerate()
            .map(|(i, x)| predict(x) - (i as f64).ln_1p())
            .collect();
        indices.sort_by(|&i, &j| scores[j].total_cmp(&scores[i]));
    }
    indices
}
