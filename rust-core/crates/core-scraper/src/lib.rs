use anyhow::{anyhow, Context};
use reqwest::Client;
use rquickjs::{Context as JsContext, Function, Module, Object, Runtime, Value};
use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::time::Duration;

pub const UA_IOS_27: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 27_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/27.0 Mobile/15E148 Safari/604.1";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NovelPlugin {
    pub id: Option<String>,
    pub name: String,
    pub version: u32,
    pub user_agent: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct FetchReq {
    url: String,
    #[serde(default = "default_get")]
    method: String,
    #[serde(default)]
    headers: HashMap<String, String>,
    body: Option<String>,
}

fn default_get() -> String {
    "GET".to_string()
}

#[derive(Debug, Serialize, Deserialize)]
struct FetchResp {
    ok: bool,
    status: u16,
    text: String,
}

fn run_fetch(ua: &str, req: FetchReq) -> FetchResp {
    let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_all().build() else {
        return FetchResp { ok: false, status: 0, text: String::new() };
    };
    let client = Client::builder()
        .user_agent(ua)
        .timeout(Duration::from_secs(20))
        .build()
        .unwrap_or_else(|_| Client::new());

    rt.block_on(async move {
        let method = reqwest::Method::from_bytes(req.method.as_bytes()).unwrap_or(reqwest::Method::GET);
        let mut builder = client.request(method, &req.url);
        for (k, v) in req.headers {
            builder = builder.header(k, v);
        }
        if let Some(body) = req.body {
            builder = builder.body(body);
        }
        match builder.send().await {
            Ok(resp) => FetchResp {
                ok: resp.status().is_success(),
                status: resp.status().as_u16(),
                text: resp.text().await.unwrap_or_default(),
            },
            Err(e) => FetchResp { ok: false, status: 0, text: e.to_string() },
        }
    })
}

fn dom_select_first(html_str: &str, css: &str) -> Option<String> {
    let sel = Selector::parse(css).ok()?;
    Html::parse_fragment(html_str).select(&sel).next().map(|el| el.html())
}

fn dom_select_all(html_str: &str, css: &str) -> Vec<String> {
    let Ok(sel) = Selector::parse(css) else { return Vec::new(); };
    let mut out = Vec::new();
    for el in Html::parse_fragment(html_str).select(&sel) {
        out.push(el.html());
    }
    out
}

fn dom_text(html_str: &str) -> String {
    let mut s = String::new();
    for t in Html::parse_fragment(html_str).root_element().text() {
        s.push_str(t);
    }
    s
}

fn dom_attr(html_str: &str, attr_name: &str) -> Option<String> {
    for child in Html::parse_fragment(html_str).root_element().children() {
        if let Some(el) = child.value().as_element() {
            return el.attr(attr_name).map(str::to_string);
        }
    }
    None
}

pub fn invoke_novel_fn(
    ext_dir: &Path,
    plugin: &NovelPlugin,
    fn_name: &str,
    args_json: &[String],
) -> anyhow::Result<String> {
    let code = fs::read_to_string(ext_dir.join("main.js"))
        .with_context(|| format!("Missing main.js in {}", ext_dir.display()))?;
    let ua = plugin.user_agent.clone().unwrap_or_else(|| UA_IOS_27.to_string());

    let runtime = Runtime::new()?;
    let context = JsContext::full(&runtime)?;

    context.with(|ctx| -> anyhow::Result<String> {
        let globals = ctx.globals();
        let ua_copy = ua.clone();

        globals.set(
            "__fetch",
            Function::new(ctx.clone(), move |req_json: String| -> String {
                let req: FetchReq = serde_json::from_str(&req_json).unwrap_or(FetchReq {
                    url: String::new(),
                    method: "GET".to_string(),
                    headers: HashMap::new(),
                    body: None,
                });
                serde_json::to_string(&run_fetch(&ua_copy, req)).unwrap_or_default()
            })?,
        )?;
        globals.set(
            "__dom_first",
            Function::new(ctx.clone(), |h: String, c: String| -> Option<String> {
                dom_select_first(&h, &c)
            })?,
        )?;
        globals.set(
            "__dom_all",
            Function::new(ctx.clone(), |h: String, c: String| -> String {
                serde_json::to_string(&dom_select_all(&h, &c)).unwrap_or_else(|_| "[]".to_string())
            })?,
        )?;
        globals.set(
            "__dom_text",
            Function::new(ctx.clone(), |h: String| -> String {
                dom_text(&h)
            })?,
        )?;
        globals.set(
            "__dom_attr",
            Function::new(ctx.clone(), |h: String, a: String| -> Option<String> {
                dom_attr(&h, &a)
            })?,
        )?;

        let prelude = r#"
            function makeNode(raw) {
                return {
                    _raw: raw,
                    selectFirst(css) {
                        const r = globalThis.__dom_first(this._raw, css);
                        return r === null || r === undefined ? null : makeNode(r);
                    },
                    select(css) {
                        const arr = JSON.parse(globalThis.__dom_all(this._raw, css));
                        const list = [];
                        for (let i = 0; i < arr.length; i++) {
                            list.push(makeNode(arr[i]));
                        }
                        return list;
                    },
                    text() { return globalThis.__dom_text(this._raw); },
                    attr(k) {
                        const v = globalThis.__dom_attr(this._raw, k);
                        return v === null || v === undefined ? null : v;
                    }
                };
            }
            globalThis.Html = { parse(s) { return makeNode(String(s ?? "")); } };
            globalThis.fetch = function(url, opts = {}) {
                const raw = JSON.parse(globalThis.__fetch(JSON.stringify({
                    url: String(url),
                    method: opts?.method ?? "GET",
                    headers: opts?.headers ?? {},
                    body: opts?.body ?? null
                })));
                return {
                    ok: Boolean(raw.ok),
                    status: raw.status ?? 0,
                    text() { return raw.text ?? ""; },
                    json() { return JSON.parse(raw.text ?? "null"); },
                    html() { return globalThis.Html.parse(raw.text ?? ""); }
                };
            };
        "#;

        ctx.eval::<(), _>(prelude).map_err(|e| anyhow!("Prelude error: {e}"))?;
        let module = Module::declare(ctx.clone(), "main.js", code).map_err(|e| anyhow!("Module error: {e}"))?;
        let (evaluated, _) = module.eval().map_err(|e| anyhow!("Eval error: {e}"))?;
        let ns: Object = evaluated.namespace().map_err(|e| anyhow!("Namespace error: {e}"))?;
        let func: Function = ns.get(fn_name).map_err(|_| anyhow!("Missing export '{fn_name}'"))?;

        let mut js_args = Vec::with_capacity(args_json.len());
        for raw in args_json {
            let v: Value = ctx
                .json_parse(raw.as_str())
                .unwrap_or_else(|_| rquickjs::String::from_str(ctx.clone(), raw).unwrap().into_value());
            js_args.push(v);
        }

        let mut call_args = rquickjs::function::Args::new(ctx.clone(), js_args.len());
        call_args.push_args(js_args)?;
        let ret: Value = func.call_arg(call_args).map_err(|e| anyhow!("Run {fn_name} error: {e}"))?;
        Ok(ctx.json_stringify(ret)?.map(|s| s.to_string()).transpose()?.unwrap_or_else(|| "null".to_string()))
    })
}
