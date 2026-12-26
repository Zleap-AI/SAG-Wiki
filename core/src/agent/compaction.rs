use super::tokens;
use crate::{models, types::{AnswerContext, ContextSummary, Message, ModelConfig}};
use anyhow::{ensure, Result};
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

// Each summary request stays inside the chat budget; larger parts mean fewer
// sequential round trips for a long transcript.
const MAX_SUMMARY_INPUT: usize = 32_768;
const FALLBACK_NOTICE: &str = "本次未能生成模型摘要。较早的对话内容已省略，保留能容纳的近期对话和本轮记录；不要假设被省略内容的细节，需要时向用户确认。";
const CARRIED_SUMMARY: &str = "\n此前生成的摘要仍然有效：\n";

const KEEP_RECENT: usize = 20_000;

pub(super) fn latest(history: &[Message]) -> Option<&ContextSummary> {
    history.iter().enumerate().rev().find_map(|(index, turn)| {
        let summary = turn.context.as_ref()?.summary.as_ref()?;
        // Legacy summaries could only cover turns before the one storing them.
        let end = index + usize::from(summary.count > 0);
        (summary.covered_turns <= end).then_some(summary)
    })
}

// Derive this list from successful local results, never from summary text or proposed arguments.
// The original records survive compaction, so a second persistent copy is unnecessary.
pub(super) fn with_files<'a>(
    text: &str, current: bool, history: impl DoubleEndedIterator<Item=&'a Message>, mut room: usize,
) -> Value {
    let available = room;
    let mut files = std::collections::BTreeMap::<&str, std::collections::BTreeSet<&str>>::new();
    for call in history.rev().flat_map(|turn| turn.tool_calls.iter().rev()) {
        if call.skipped || call.denied || call.is_error { continue; }
        let Some(result) = &call.result else { continue };
        let (action, path) = match (call.server_name.as_deref(), call.tool_name.as_deref()) {
            (Some("SAG"), Some("read")) => ("read", &result["structuredContent"]["path"]),
            (Some("SAG Wiki"), Some("write")) => ("created", &result["saved_path"]),
            (Some("SAG Wiki"), Some("edit")) => ("edited", &result["saved_path"]),
            _ => continue,
        };
        let Some(path) = path.as_str() else { continue };
        if files.get(action).is_some_and(|paths| paths.contains(path)) { continue; }
        let cost = models::estimate(&json!(path)) + 12;
        if cost > room { break; }
        room -= cost;
        files.entry(action).or_default().insert(path);
    }
    let base = summary_message(text, current);
    if files.is_empty() { return base; }
    let record = json!({"context_summary":text,"source_ids_are_current":current,"file_operations":files});
    let full = json!({"role":"user","content":record.to_string()});
    if models::estimate(&full).saturating_sub(models::estimate(&base)) <= available { full } else { base }
}

const PROMPT: &str = include_str!("../../prompts/context-summary.md");

pub(super) struct Compacted {
    pub messages: Vec<Value>,
    pub summary: Option<ContextSummary>,
    pub retained_history: usize,
    pub input_tokens: Option<usize>,
    pub output_tokens: Option<usize>,
}

struct Fitted {
    next: Vec<Value>,
    older: Vec<Value>,
    retained_history: usize,
}

// Walk back over whole turns. A tool call and its replies always move together.
fn recent_start(messages: &[Value], lengths: &[usize], available: usize) -> (usize, usize) {
    let mut start = messages.len();
    let mut remaining = available.min(KEEP_RECENT);
    let mut kept = 0;
    for &len in lengths.iter().rev() {
        let cost = models::message_tokens(&messages[start-len..start]) - models::message_tokens(&[]);
        if cost > remaining { break; }
        remaining -= cost;
        start -= len;
        kept += 1;
    }
    (start, kept)
}

fn fit(
    messages: &[Value], history_start: usize, turns: &[usize], question: &Value,
    definitions: &[Value], budget: usize, summarizing: bool,
) -> Result<Fitted> {
    let start = history_start + turns.iter().sum::<usize>();
    let mut boundary = messages[start..].iter()
        .rposition(|item| item["role"] == "assistant" && item["tool_calls"].is_array())
        .map_or(messages.len(), |index| start + index);
    // On failure the original question must fit verbatim. Never send a placeholder
    // that asks the model to follow a summary that was not generated.
    let slot = if summarizing { json!({"role":"user","content":""}) } else { summary_message(FALLBACK_NOTICE, false) };
    let mut next = vec![messages[0].clone(), slot, question.clone()];
    let space = if summarizing { budget - budget / 4 } else { budget };
    let summarize_question = tokens(&next, definitions) > space;
    if summarize_question {
        let text = question["content"].as_str().ok_or_else(|| anyhow::anyhow!(
            "本轮照片和问题超过模型上下文预算，请减少照片或文字，或提高上下文上限"
        ))?;
        ensure!(summarizing, "系统提示词、工具定义或问题超过上下文预算，请缩短内容、减少绑定工具或提高上限");
        let mut content: Value = serde_json::from_str(text)?;
        content["question"] = json!("根据上下文摘要继续完成用户当前的请求，遵守其中保留的要求。");
        next[2]["content"] = json!(content.to_string());
        boundary = messages.len();
        ensure!(tokens(&next, definitions) <= space, "系统提示词、工具定义或查询范围超过上下文预算，请调整配置");
    }
    next.extend_from_slice(&messages[boundary..]);
    if tokens(&next, definitions) > space {
        boundary = messages.len();
        next.truncate(3);
    }
    let (cut, retained_history) = recent_start(&messages[..start], turns, space - tokens(&next, definitions));
    next.splice(2..2, messages[cut..start].iter().cloned());
    let mut older = messages[1..cut].to_vec();
    // Include the question for a split tool sequence, but never summarize retained turns twice.
    if boundary > start + 1 || summarize_question {
        older.extend_from_slice(&messages[start..boundary]);
    }
    Ok(Fitted { next, older, retained_history })
}

pub(super) async fn compact(
    client: &reqwest::Client, config: &ModelConfig, key: &str,
    messages: &[Value], history_start: usize, turns: &[usize], question: &Value, history_count: usize,
    definitions: &[Value], budget: usize, timeout: u64, runtime: &sag_protocol::runtime::RuntimeSettings, cancel: &CancellationToken,
    mut progress: impl FnMut(&str),
) -> Result<Compacted> {
    let Fitted { mut next, older, retained_history } = fit(messages, history_start, turns, question, definitions, budget, true)?;
    let allowance = (budget - tokens(&next, definitions) - 32).min(budget / 5);
    let (text, input_tokens, output_tokens) = summarize(
        client, config, key, &older, budget, allowance, timeout, runtime, cancel, &mut progress,
    ).await?;
    next[1] = summary_message(&text, true);
    ensure!(tokens(&next, definitions) <= budget, "模型生成的上下文摘要仍超过预算，原始记录已保留");
    Ok(Compacted {
        messages: next,
        summary: Some(ContextSummary { text, covered_turns: history_count - retained_history, count: 1 }),
        retained_history,
        input_tokens,
        output_tokens,
    })
}

// Without a model summary, continue from the recent turn and this turn's records.
// Nothing is persisted, so the next turn tries a model summary again.
pub(super) fn fallback(
    messages: &[Value], history_start: usize, turns: &[usize], question: &Value, definitions: &[Value], budget: usize,
) -> Result<Compacted> {
    let Fitted { mut next, retained_history, .. } = fit(messages, history_start, turns, question, definitions, budget, false)?;
    // A summary already in place (from an earlier turn or earlier in this turn) still
    // holds the user's constraints; keep it with the notice when it fits.
    let carried = messages.get(1).and_then(|item| item["content"].as_str())
        .and_then(|text| serde_json::from_str::<Value>(text).ok())
        .and_then(|value| value.get("context_summary")?.as_str().map(str::to_owned))
        // An earlier fallback notice is not a summary; keep only the summary it carried.
        .and_then(|text| match text.strip_prefix(FALLBACK_NOTICE) {
            Some(rest) => rest.strip_prefix(CARRIED_SUMMARY).map(str::to_owned),
            None => Some(text),
        });
    if let Some(text) = carried {
        next[1] = summary_message(&format!("{FALLBACK_NOTICE}{CARRIED_SUMMARY}{text}"), false);
        if tokens(&next, definitions) <= budget {
            return Ok(Compacted { messages: next, summary: None, retained_history, input_tokens: None, output_tokens: None });
        }
        next[1] = summary_message(FALLBACK_NOTICE, false);
    }
    Ok(Compacted { messages: next, summary: None, retained_history, input_tokens: None, output_tokens: None })
}

pub(super) fn summary_message(text: &str, current_sources: bool) -> Value {
    json!({"role":"user","content":json!({"context_summary":text,"source_ids_are_current":current_sources}).to_string()})
}

/// Manual compaction runs without opening any tools or adding a chat turn.
pub(crate) async fn manual(
    client: &reqwest::Client, key: &str, settings: &crate::types::Settings,
    history: &mut [Message], cancel: &CancellationToken,
) -> Result<()> {
    let previous = latest(history);
    let covered = previous.map_or(0, |summary| summary.covered_turns);
    ensure!(covered < history.len(), "没有新的对话可压缩");
    let (limit, output) = models::chat_window(&settings.answer, settings.answer_context_tokens, settings.answer_output_tokens);
    let budget = if limit == 0 { usize::MAX } else { limit - output };
    let mut records = Vec::new();
    if let Some(summary) = previous {
        records.push(summary_message(&summary.text, false));
    }
    let start = records.len();
    for turn in &history[covered..] {
        let calls: Vec<_> = turn.tool_calls.iter().map(|call| json!({
            "tool":call.tool_name, "error":call.error, "skipped":call.skipped || call.denied,
            "saved_path":call.result.as_ref().and_then(|r| r.get("saved_path"))
        })).collect();
        records.push(json!({"role":"user","content":json!({
            "question":turn.question, "answer":crate::skills::final_answer(turn), "tools":calls
        }).to_string()}));
    }
    // A short chat fits entirely in the recent window. An explicit request still summarizes it.
    let (mut cut, mut kept) = recent_start(&records, &vec![1; records.len()-start], budget / 2);
    if cut == start { cut = records.len(); kept = 0; }
    let (text, _, _) = summarize(client, &settings.answer, key, &records[..cut], budget, 2048,
        settings.timeout_secs, &settings.runtime, cancel, |_: &str| {}).await?;
    ensure!(!cancel.is_cancelled(), "已停止");
    let summary = ContextSummary {
        text, covered_turns: history.len() - kept,
        count: previous.map_or(1, |s| s.count.max(1) + 1),
    };
    let mut next = vec![with_files(&summary.text, false, history.iter(), budget / 4)];
    next.extend_from_slice(&records[cut..]);
    let context = &mut history.last_mut().unwrap().context;
    let context = context.get_or_insert_with(AnswerContext::default);
    context.limit = limit;
    context.reserved_output = output;
    context.estimated_input = tokens(&next, &[]);
    context.omitted_history = summary.covered_turns;
    context.summary = Some(summary);
    context.summary_error = None;
    Ok(())
}

async fn summarize(
    client: &reqwest::Client, config: &ModelConfig, key: &str,
    messages: &[Value], budget: usize, allowance: usize, timeout: u64,
    runtime: &sag_protocol::runtime::RuntimeSettings, cancel: &CancellationToken,
    mut progress: impl FnMut(&str),
) -> Result<(String, Option<usize>, Option<usize>)> {
    let transcript = messages.iter().map(|message| {
        if let Some(parts) = message["content"].as_array() {
            let text: Vec<_> = parts.iter().filter(|part| part["type"] == "text").collect();
            json!({"role":message["role"], "content":text}).to_string()
        } else if message.get("reasoning_content").is_some() || message.get("reasoning_text").is_some() {
            // Provider replay data must not become summary text.
            json!({"role":message["role"], "content":message["content"], "tool_calls":message["tool_calls"]}).to_string()
        } else {
            message.to_string()
        }
    }).collect::<Vec<_>>().join("\n");
    ensure!(!transcript.is_empty(), "没有可总结的上下文");
    let target = allowance.min(budget / 5).min(2048);
    // Reserve output even when the chat output reservation was smaller than the summary.
    let request_budget = budget.min(MAX_SUMMARY_INPUT).saturating_sub(target + 32);
    let system = format!("{PROMPT}\n摘要目标长度不超过 {target} tokens。只返回摘要正文。");
    let mut summary = String::new();
    let mut offset = 0;
    let mut completed = 0;
    let mut input_tokens = None;
    let mut output_tokens = None;
    while offset < transcript.len() {
        // Checkpoint: summary + offset advance only after a complete, validated response.
        let remaining = &transcript[offset..];
        let mut request = vec![json!({"role":"system","content":system}), json!({"role":"user","content":""})];
        let mut low = 0;
        let remaining_chars = remaining.chars().count();
        let mut high = remaining_chars;
        while low < high {
            let count = low + (high - low).div_ceil(2);
            let end = remaining.char_indices().nth(count).map_or(remaining.len(), |(index, _)| index);
            request[1]["content"] = json!(json!({"previous_summary":summary,"transcript_part":&remaining[..end]}).to_string());
            if tokens(&request, &[]) <= request_budget { low = count; } else { high = count - 1; }
        }
        ensure!(low > 0, "上下文预算不足以生成摘要，请提高预算");
        let mut end = remaining.char_indices().nth(low).map_or(remaining.len(), |(index, _)| index);
        request[1]["content"] = json!(json!({"previous_summary":summary,"transcript_part":&remaining[..end]}).to_string());
        // Later parts hold about as many characters as this one; the total is an estimate.
        let total = completed + 1 + (remaining_chars - low).div_ceil(low);
        progress(&format!("正在压缩上下文：第 {}/{total} 块", completed + 1));
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(runtime.retry_total_secs);
        let mut failures = 0;
        let mut refinements = 0;
        loop {
            let payload = models::summary_payload(config, request.clone(), target)?;
            let result = tokio::select! {
                _ = cancel.cancelled() => return Err(anyhow::anyhow!("已停止")),
                result = tokio::time::timeout_at(deadline,
                    models::summary_turn(client, config, key, &payload, timeout, runtime, cancel)
                ) => result.map_err(|_| anyhow::anyhow!("上下文摘要请求超过总时间限制"))?,
            };
            let turn = match result {
                Ok(turn) => turn,
                Err(error) => {
                    if !cancel.is_cancelled() && models::summary_output_limited(&error) && refinements == 0 {
                        // A truncated draft may omit late facts: retry the original input,
                        // with a tighter target, rather than summarize the partial draft.
                        refinements += 1;
                        request[0]["content"] = json!(format!("{system}\n请进一步精简，将摘要控制在 {} tokens 内。", (target / 2).max(1)));
                        continue;
                    }
                    if cancel.is_cancelled() || failures >= runtime.retry_count || !models::retryable_summary_error(&error) {
                        return Err(error);
                    }
                    let delay = runtime.retry_base_secs.saturating_mul(1u64 << failures.min(10)).min(runtime.retry_max_secs);
                    failures += 1;
                    // On transport failure, retry only the current part, with less input.
                    // A length-refinement request must keep its own draft instead.
                    if refinements == 0 && failures > 1 {
                        let count = remaining[..end].chars().count();
                        if count > 1 {
                            end = remaining.char_indices().nth(count.div_ceil(2)).unwrap().0;
                            request[1]["content"] = json!(json!({"previous_summary":summary,"transcript_part":&remaining[..end]}).to_string());
                        }
                    }
                    progress(&format!("正在重试上下文压缩：第 {}/{total} 块，第 {failures} 次重试", completed + 1));
                    tokio::select! {
                        _ = cancel.cancelled() => return Err(anyhow::anyhow!("已停止")),
                        _ = tokio::time::sleep_until(deadline) => return Err(anyhow::anyhow!("上下文摘要请求超过总时间限制")),
                        _ = tokio::time::sleep(std::time::Duration::from_secs(delay)) => {},
                    }
                    continue;
                }
            };
            if let Some(n) = turn.input_tokens { input_tokens = Some(input_tokens.unwrap_or(0) + n); }
            if let Some(n) = turn.output_tokens { output_tokens = Some(output_tokens.unwrap_or(0) + n); }
            ensure!(turn.tool_calls.is_empty(), "摘要请求不能调用工具");
            ensure!(!turn.text.trim().is_empty(), "模型没有返回有效的上下文摘要");
            // The provider's count can include reasoning tokens and the local estimate can
            // overcount CJK text; the smaller one describes the summary that was returned.
            let local = models::estimate(&json!(turn.text));
            let produced = turn.output_tokens.filter(|n| *n > 0).map_or(local, |n| n.min(local));
            if produced <= allowance {
                summary = turn.text;
                break;
            }
            ensure!(refinements == 0, "模型生成的摘要超过预算，请重试或提高预算");
            refinements += 1;
            request[1]["content"] = json!(json!({"previous_summary":turn.text,"instruction":format!("保留关键任务和约束，将这份摘要进一步压缩到 {target} tokens 内。")}).to_string());
            ensure!(tokens(&request, &[]) <= request_budget, "摘要超过模型可处理的上下文预算");
        }
        offset += end;
        completed += 1;
    }
    Ok((summary, input_tokens, output_tokens))
}

#[cfg(test)]
mod tests;
