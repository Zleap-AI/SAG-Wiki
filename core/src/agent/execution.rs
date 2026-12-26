use super::{
    read_spilled_result, Arguments, ExternalTool, McpSession, ReadToolResultArgs, SearchOutput,
};
use anyhow::{ensure, Context, Result};
use futures_util::future::Either;
use serde_json::Value;
use std::{future::Future, path::Path};
use tokio_util::sync::CancellationToken;

pub(super) enum Prepared<'a> {
    Bound(&'a McpSession, &'a ExternalTool, Value),
    Search(String),
    Read(&'a Path, ReadToolResultArgs),
}

pub(super) enum Output<'a> {
    Bound(&'a ExternalTool, Value),
    Search(String, SearchOutput),
    Read(Value),
}

impl<'a> Prepared<'a> {
    pub fn parse(
        name: &str,
        raw: &str,
        route: Option<(&'a McpSession, &'a ExternalTool)>,
        spill: Option<&'a Path>,
    ) -> Result<Self> {
        if let Some((session, tool)) = route {
            let args = serde_json::from_str(raw)?;
            return Ok(Self::Bound(session, tool, Value::Object(args)));
        }
        if name == "read_tool_result" {
            return Ok(Self::Read(
                spill.context("当前会话没有可读取的工具结果")?,
                serde_json::from_str(raw)?,
            ));
        }
        let Arguments { query } = serde_json::from_str(raw)?;
        ensure!(!query.trim().is_empty(), "query 不能为空");
        ensure!(query.chars().count() <= 2000, "query 不能超过 2000 字符");
        Ok(Self::Search(query))
    }

    // Create the search future before returning so that the next call can
    // borrow the same FnMut while an earlier query is still running.
    pub fn start<Fut: Future<Output = Result<SearchOutput>>>(
        self,
        name: &'a str,
        search: &mut impl FnMut(String) -> Fut,
        cancel: &'a CancellationToken,
        writing: Result<Option<crate::skills::Writing>>,
    ) -> impl Future<Output = Result<Output<'a>>> {
        if let Self::Search(query) = self {
            let pending = search(query.clone());
            return Either::Left(async move {
                tokio::select! {
                    biased;
                    _ = cancel.cancelled() => anyhow::bail!("已停止"),
                    found = pending => Ok(Output::Search(query, found?)),
                }
            });
        }
        Either::Right(async move {
            ensure!(!cancel.is_cancelled(), "已停止");
            match self {
                Self::Bound(session, tool, args) => {
                    let response = match writing? {
                        Some(note) => {
                            session
                                .call_with_writing(name, args, cancel, Some(note))
                                .await?
                        }
                        None => session.call(name, args, cancel).await?,
                    };
                    Ok(Output::Bound(tool, response))
                }
                Self::Read(dir, args) => {
                    let dir = dir.to_owned();
                    let data =
                        tokio::task::spawn_blocking(move || read_spilled_result(&dir, &args))
                            .await??;
                    Ok(Output::Read(data))
                }
                Self::Search(_) => unreachable!(),
            }
        })
    }
}
