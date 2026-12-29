//! Zetlyn block helper (protocol 1), given by Zetlyn: do not change it. A block app only writes
//! `handle`; this runs it.
//!
//! ```ignore
//! mod zetlyn_block;
//! use zetlyn_block::{Out, Request};
//!
//! async fn handle(req: Request) -> Out {
//!     // req.data: the item so far; req.settings: the block's settings
//!     Out::passed(serde_json::json!({ "x": 1 }), "what happened")
//! }
//!
//! #[tokio::main]
//! async fn main() {
//!     zetlyn_block::run(handle).await;
//! }
//! ```
//!
//! Outcomes: passed (go on), sorted out (the item stops), failed (with a note), and split with
//! items `[{"id": "<stable id>", "kind": "record", "data": {...}}]`: each goes on alone into the
//! next part of the flow (Zetlyn enters them; ids seen before are skipped).
//!
//! `<binary> --test` runs `handle` on the requests in `tests.json` (next to `Cargo.toml`), without
//! a kernel, and checks each `expect` (`{"outcome": ..., "data_has": [...]}`): exit 0 if all pass.
//!
//! Live, the app connects with its own key (`KERNABLE_KEY`, `KERNABLE_URL`, `KERNABLE_SERVICE`
//! and `ZETLYN_BLOCK_KIND` are set by Zetlyn). Its key may only listen to `BlockRequested_<kind>`
//! and send `CompleteBlock`.

#![allow(dead_code)]

use std::future::Future;

use serde::Deserialize;
use serde_json::{Value, json};

pub const PROTOCOL: u32 = 1;

/// What the flow asks the block to do with an item.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Request {
    pub block: String,
    #[serde(default)]
    pub block_type: String,
    #[serde(default)]
    pub settings: Value,
    #[serde(default)]
    pub mandate: String,
    #[serde(default)]
    pub kind: String,
    /// The item's data so far.
    #[serde(default)]
    pub data: Value,
}

/// What the block did with the item.
#[derive(Clone, Debug)]
pub struct Out {
    pub outcome: Outcome,
    pub data: Value,
    pub note: String,
    /// For `Outcome::Split`: the new items.
    pub items: Vec<Value>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Passed,
    SortedOut,
    Split,
    Failed,
}

impl Outcome {
    fn code(self) -> i64 {
        match self {
            Outcome::Passed => 0,
            Outcome::SortedOut => 1,
            Outcome::Split => 2,
            Outcome::Failed => 3,
        }
    }

    fn named(s: &str) -> Option<Outcome> {
        match s {
            "passed" => Some(Outcome::Passed),
            "sorted out" => Some(Outcome::SortedOut),
            "split" => Some(Outcome::Split),
            "failed" => Some(Outcome::Failed),
            _ => None,
        }
    }
}

impl Out {
    pub fn passed(data: Value, note: impl Into<String>) -> Out {
        Out { outcome: Outcome::Passed, data, note: note.into(), items: vec![] }
    }

    pub fn sorted_out(note: impl Into<String>) -> Out {
        Out { outcome: Outcome::SortedOut, data: json!({}), note: note.into(), items: vec![] }
    }

    pub fn failed(note: impl Into<String>) -> Out {
        Out { outcome: Outcome::Failed, data: json!({}), note: note.into(), items: vec![] }
    }

    /// One new item per thing found: `item(id, data)` builds one.
    pub fn split(items: Vec<Value>, data: Value, note: impl Into<String>) -> Out {
        Out { outcome: Outcome::Split, data, note: note.into(), items }
    }
}

/// A new item for `Out::split`, with a stable id (e.g. its URL) so it is entered once.
pub fn item(id: impl Into<String>, data: Value) -> Value {
    json!({ "id": id.into(), "kind": "record", "data": data })
}

fn complete(req: &Request, out: Out) -> Value {
    let mut data = if out.data.is_object() { out.data } else { json!({}) };
    if out.outcome == Outcome::Split {
        data["items"] = Value::Array(out.items);
    }
    let note: String = out.note.chars().take(500).collect();
    json!({ "block": req.block, "outcome": out.outcome.code(), "data": data, "note": note })
}

async fn safe<F, Fut>(handle: &F, req: Request) -> Value
where
    F: Fn(Request) -> Fut,
    Fut: Future<Output = Out>,
{
    // A panic in handle is reported as failed, never crashes the app.
    let r = req.clone();
    match futures_catch(handle(req)).await {
        Ok(out) => complete(&r, out),
        Err(msg) => complete(&r, Out::failed(format!("the block panicked: {msg}"))),
    }
}

async fn futures_catch<Fut: Future<Output = Out>>(fut: Fut) -> Result<Out, String> {
    use std::panic::AssertUnwindSafe;
    let fut = std::pin::pin!(fut);
    let mut fut = AssertUnwindSafe(fut);
    std::future::poll_fn(move |cx| match std::panic::catch_unwind(AssertUnwindSafe(|| fut.as_mut().poll(cx))) {
        Ok(p) => p.map(Ok),
        Err(e) => std::task::Poll::Ready(Err(e
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| e.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "panic".into()))),
    })
    .await
}

async fn test<F, Fut>(handle: F)
where
    F: Fn(Request) -> Fut,
    Fut: Future<Output = Out>,
{
    // The app's folder: Zetlyn runs the test there; a plain `cargo run -- --test` works too (cargo
    // names the project's folder when it runs the program). Never a path compiled in: the same
    // source builds to the same program in any folder.
    let dir = if std::path::Path::new("tests.json").exists() { ".".to_string() } else { std::env::var("CARGO_MANIFEST_DIR").unwrap_or_else(|_| ".".into()) };
    let raw = std::fs::read_to_string(std::path::Path::new(&dir).join("tests.json")).unwrap_or_else(|_| "[]".into());
    let cases: Vec<Value> = serde_json::from_str(&raw).unwrap_or_default();
    let kind = std::env::var("ZETLYN_BLOCK_KIND").unwrap_or_else(|_| "test".into());
    let mut failed = 0;
    let mut results = vec![];
    for (i, case) in cases.iter().enumerate() {
        let mut req = json!({ "block": "test", "block_type": kind, "settings": {}, "mandate": "test", "kind": "record", "data": {} });
        if let Some(r) = case["request"].as_object() {
            for (k, v) in r {
                req[k] = v.clone();
            }
        }
        let req: Request = serde_json::from_value(req).unwrap_or_default();
        let got = safe(&handle, req).await;
        let expect = &case["expect"];
        let mut ok = true;
        if let Some(o) = expect["outcome"].as_str() {
            ok &= Outcome::named(o).map(Outcome::code) == got["outcome"].as_i64();
        }
        for k in expect["data_has"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            ok &= got["data"].get(k).is_some();
        }
        if !ok {
            failed += 1;
        }
        let mut shown = got.clone();
        if let Some(items) = shown["data"]["items"].as_array().map(Vec::len) {
            shown["data"]["items"] = json!(format!("{items} item(s)"));
        }
        results.push(json!({ "case": i, "ok": ok, "got": shown }));
    }
    let report = json!({ "protocol": PROTOCOL, "cases": cases.len(), "failed": failed, "results": results });
    println!("{}", serde_json::to_string_pretty(&report).unwrap_or_default());
    std::process::exit(if failed > 0 || cases.is_empty() { 1 } else { 0 });
}

/// Runs the block: `--test` runs `tests.json`; otherwise it serves its requests until stopped.
pub async fn run<F, Fut>(handle: F)
where
    F: Fn(Request) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = Out> + Send + 'static,
{
    if std::env::args().any(|a| a == "--test") {
        test(handle).await;
        return;
    }
    if let Err(e) = serve(handle).await {
        eprintln!("block stopped: {e}");
        std::process::exit(1);
    }
}

async fn serve<F, Fut>(handle: F) -> Result<(), kernable::BoxError>
where
    F: Fn(Request) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = Out> + Send + 'static,
{
    use std::sync::Arc;

    use kernable::{App, Error, Kernable, Options, Submit, domain};

    let kind = std::env::var("ZETLYN_BLOCK_KIND")?;
    let service = std::env::var("KERNABLE_SERVICE").unwrap_or_else(|_| format!("block-{}", kind.replace('_', "-")));
    let handle = Arc::new(handle);
    let zetlyn = domain("work");
    zetlyn.reactor(&format!("block-app-{}", kind.replace('_', "-"))).on(format!("BlockRequested_{kind}").as_str(), move |data: Value, evt, ctx| {
        let handle = Arc::clone(&handle);
        async move {
            let req: Request = serde_json::from_value(data)?;
            let block = req.block.clone();
            let payload = safe(handle.as_ref(), req).await;
            let cmd = Submit::new("work", "item", &evt.aggregate_id, "CompleteBlock").id(format!("done-{}-{block}", evt.aggregate_id)).data(payload);
            match ctx.submit(cmd).await {
                Ok(_) => Ok(()),
                // Late already, or done before a redelivery; or committed and not settled yet.
                Err(Error::Rejected(r)) if r.code == "not_running" => Ok(()),
                Err(Error::NotSettled(_)) => Ok(()),
                Err(e) => Err(e.into()),
            }
        }
    });
    let kernable = Kernable::new(Options::default())?;
    let app = kernable.app(App::new().service(&service).domain(&zetlyn))?;
    app.run().await?;
    Ok(())
}
