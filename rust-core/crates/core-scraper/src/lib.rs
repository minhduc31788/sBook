use anyhow::{anyhow, Context};
use rquickjs::{Context as JsContext, Function, Module, Object, Runtime, Value};
use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

pub const UA_IOS_27: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 27_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/27.0 Mobile/15E148 Safari/604.1";
pub const UA_MAC_SAFARI: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/19.0 Safari/605.1.15";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ExtensionType {
    Novel,
    Comic,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkConfig {
    #[serde(default = "default_threads")]
    pub threads: usize,
    #[serde(default)]
    pub delay: u64,
    #[serde(default)]
    pub desktop: bool,
}

fn default_threads() -> usize {
    4
}

impl Default for NetworkConfig {
    fn default() -> Self {
        Self {
            threads: 4,
            delay: 0,
            desktop: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginManifest {
    pub id: Option<String>,
    pub name: String,
    pub author: Option<String>,
    pub version: u32,
    #[serde(rename = "type")]
    pub ext_type: ExtensionType,
    pub locale: Option<String>,
    #[serde(default)]
    pub nsfw: bool,
    pub homepage: Option<String>,
    pub regexp: Option<String>,
    #[serde(default)]
    pub network: NetworkConfig,
    #[serde(default)]
    pub config: serde_json::Value,
}

impl PluginManifest {
    pub fn resolved_id(&self, folder_name: &str) -> String {
        self.id
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(folder_name)
            .to_string()
    }

    pub fn active_user_agent(&self) -> &'static str {
        if self.network.desktop {
            UA_MAC_SAFARI
        } else {
            UA_IOS_27
        }
    }
}

#[derive(Debug, Clone)]
pub struct InstalledExtension {
    pub id: String,
    pub dir: PathBuf,
    pub manifest: PluginManifest,
    pub main_mtime: Option<SystemTime>,
}

pub fn scan_extensions(extensions_dir: &Path) -> anyhow::Result<Vec<InstalledExtension>> {
    let mut list = Vec::new();
    if !extensions_dir.exists() {
        return Ok(list);
    }

    for entry in fs::read_dir(extensions_dir)? {
        let entry = entry?;
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let manifest_path = path.join("plugin.json");
        let main_path = path.join("main.js");
        if !manifest_path.exists() || !main_path.exists() {
            continue;
        }
        let raw_manifest = fs::read_to_string(&manifest_path)
            .with_context(|| format!("read {}", manifest_path.display()))?;
        let manifest: PluginManifest = serde_json::from_str(&raw_manifest)
            .with_context(|| format!("parse {}", manifest_path.display()))?;
        let folder_name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("unknown");
        let main_mtime = fs::metadata(&main_path).and_then(|m| m.modified()).ok();

        list.push(InstalledExtension {
            id: manifest.resolved_id(folder_name),
            dir: path,
            manifest,
            main_mtime,
        });
    }

    list.sort_by(|a, b| a.manifest.name.cmp(&b.manifest.name));
    Ok(list)
}

#[derive(Debug, Serialize, Deserialize)]
struct NativeFetchReq {
    url: String,
    #[serde(default = "default_method")]
    method: String,
    #[serde(default)]
    headers: HashMap<String, String>,
    body: Option<String>,
}

fn default_method() -> String {
    "GET".to_string()
}

#[derive(Debug, Serialize, Deserialize)]
struct NativeFetchResp {
    ok: bool,
    status: u16,
    url: String,
    text: String,
}

fn build_http_client(default_ua: &str) -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(default_ua)
        .timeout(Duration::from_secs(20))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
}

fn exec_native_fetch(client: &reqwest::Client, req: NativeFetchReq) -> NativeFetchResp {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build();

    let Ok(rt) = rt else {
        return NativeFetchResp {
            ok: false,
            status: 0,
            url: req.url,
            text: String::new(),
        };
    };

    rt.block_on(async move {
        let method = reqwest::Method::from_bytes(req.method.as_bytes()).unwrap_or(reqwest::Method::GET);
        // Giữ nguyên URL đầu vào, tuyệt đối không tự cắt '/' hay nối host
        let mut builder = client.request(method, &req.url);
        for (k, v) in req.headers {
            builder = builder.header(k, v);
        }
        if let Some(body) = req.body {
            builder = builder.body(body);
        }
        match builder.send().await {
            Ok(resp) => {
                let status = resp.status().as_u16();
                let ok = resp.status().is_success();
                let final_url = resp.url().to_string();
                let text = resp.text().await.unwrap_or_default();
                NativeFetchResp {
                    ok,
                    status,
                    url: final_url,
                    text,
                }
            }
            Err(err) => NativeFetchResp {
                ok: false,
                status: 0,
                url: req.url,
                text: err.to_string(),
            },
        }
    })
}

fn query_html_all(html_str: &str, css: &str) -> Vec<String> {
    let Ok(selector) = Selector::parse(css) else {
        return Vec::new();
    };
    let doc = Html::parse_fragment(html_str);
    doc.select(&selector).map(|el| el.html()).collect()
}

fn query_html_first(html_str: &str, css: &str) -> Option<String> {
    let selector = Selector::parse(css).ok()?;
    let doc = Html::parse_fragment(html_str);
    doc.select(&selector).next().map(|el| el.html())
}

fn query_html_text(html_str: &str) -> String {
    let doc = Html::parse_fragment(html_str);
    doc.root_element().text().collect::<Vec<_>>().join("")
}

fn query_html_attr(html_str: &str, attr_name: &str) -> Option<String> {
    let doc = Html::parse_fragment(html_str);
    for child in doc.root_element().children() {
        if let Some(el) = child.value().as_element() {
            return el.attr(attr_name).map(|v| v.to_string());
        }
    }
    None
}

pub struct ScriptInvocationResult {
    pub json_output: String,
    pub logs: Vec<String>,
}

/// Thực thi một hàm xuất khẩu từ `main.js` (ví dụ: `home`, `list`, `search`, `detail`, `toc`, `chap`)
pub fn invoke_extension_fn(
    ext_dir: &Path,
    manifest: &PluginManifest,
    user_config: &HashMap<String, serde_json::Value>,
    fn_name: &str,
    args_json: &[String],
) -> anyhow::Result<ScriptInvocationResult> {
    let main_path = ext_dir.join("main.js");
    let script_code = fs::read_to_string(&main_path)
        .with_context(|| format!("Cannot read {}", main_path.display()))?;

    let logs: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let logs_ref = logs.clone();

    let default_ua = manifest.active_user_agent().to_string();
    let client = build_http_client(&default_ua);
    let client_single = client.clone();
    let client_batch = client.clone();
    let config_json = serde_json::to_string(user_config)?;

    let runtime = Runtime::new()?;
    let context = JsContext::full(&runtime)?;

    let json_output: String = context.with(|ctx| -> anyhow::Result<String> {
        let globals = ctx.globals();

        // Native bindings
        globals.set(
            "__native_log",
            Function::new(ctx.clone(), move |msg: String| {
                if let Ok(mut guard) = logs_ref.lock() {
                    guard.push(msg);
                }
            })?,
        )?;

        globals.set(
            "__native_fetch",
            Function::new(ctx.clone(), move |req_json: String| -> String {
                let req: NativeFetchReq = serde_json::from_str(&req_json).unwrap_or(NativeFetchReq {
                    url: String::new(),
                    method: "GET".to_string(),
                    headers: HashMap::new(),
                    body: None,
                });
                let resp = exec_native_fetch(&client_single, req);
                serde_json::to_string(&resp).unwrap_or_else(|_| r#"{"ok":false,"status":0,"url":"","text":""}"#.to_string())
            })?,
        )?;

        globals.set(
            "__native_fetch_all",
            Function::new(ctx.clone(), move |reqs_json: String| -> String {
                let reqs: Vec<NativeFetchReq> = serde_json::from_str(&reqs_json).unwrap_or_default();
                let mut resps = Vec::with_capacity(reqs.len());
                for r in reqs {
                    resps.push(exec_native_fetch(&client_batch, r));
                }
                serde_json::to_string(&resps).unwrap_or_else(|_| "[]".to_string())
            })?,
        )?;

        globals.set(
            "__native_html_select",
            Function::new(ctx.clone(), |html: String, css: String| -> String {
                serde_json::to_string(&query_html_all(&html, &css)).unwrap_or_else(|_| "[]".to_string())
            })?,
        )?;

        globals.set(
            "__native_html_select_first",
            Function::new(ctx.clone(), |html: String, css: String| -> Option<String> {
                query_html_first(&html, &css)
            })?,
        )?;

        globals.set(
            "__native_html_text",
            Function::new(ctx.clone(), |html: String| -> String {
                query_html_text(&html)
            })?,
        )?;

        globals.set(
            "__native_html_attr",
            Function::new(ctx.clone(), |html: String, name: String| -> Option<String> {
                query_html_attr(&html, &name)
            })?,
        )?;

        globals.set("__sbook_config_raw", config_json)?;
        globals.set("__sbook_ua_ios", UA_IOS_27)?;
        globals.set("__sbook_ua_mac", UA_MAC_SAFARI)?;
        globals.set("__sbook_ua_current", default_ua)?;

        // Host API JS Prelude (Html.parse, fetch, fetchAll, Config.get, UserAgent, Log, console)
        let prelude = r#"
            globalThis.__sbook_cfg = JSON.parse(globalThis.__sbook_config_raw || "{}");
            globalThis.Config = {
                get(key, fallback = null) {
                    return Object.prototype.hasOwnProperty.call(globalThis.__sbook_cfg, key)
                        ? globalThis.__sbook_cfg[key]
                        : fallback;
                }
            };
            globalThis.UserAgent = {
                ios() { return globalThis.__sbook_ua_ios; },
                mac() { return globalThis.__sbook_ua_mac; },
                current() { return globalThis.__sbook_ua_current; }
            };
            globalThis.Log = {
                log(...args) {
                    globalThis.__native_log(args.map(a => typeof a === "string" ? a : JSON.stringify(a)).join(" "));
                }
            };
            globalThis.console = {
                log: (...args) => globalThis.Log.log(...args),
                warn: (...args) => globalThis.Log.log("[WARN]", ...args),
                error: (...args) => globalThis.Log.log("[ERR]", ...args)
            };
            function makeHtmlNode(rawHtml) {
                return {
                    _raw: rawHtml,
                    select(css) {
                        const arr = JSON.parse(globalThis.__native_html_select(this._raw, css));
                        const out = [];
                        for (let i = 0; i < arr.length; i++) {
                            out.push(makeHtmlNode(arr[i]));
                        }
                        return out;
                    },
                    selectFirst(css) {
                        const first = globalThis.__native_html_select_first(this._raw, css);
                        return first === null || first === undefined ? null : makeHtmlNode(first);
                    },
                    text() {
                        return globalThis.__native_html_text(this._raw);
                    },
                    html() {
                        return this._raw;
                    },
                    attr(name) {
                        const val = globalThis.__native_html_attr(this._raw, name);
                        return val === null || val === undefined ? null : val;
                    }
                };
            }
            globalThis.Html = {
                parse(str) {
                    return makeHtmlNode(String(str ?? ""));
                }
            };
            function wrapResponse(rawResp) {
                return {
                    ok: Boolean(rawResp.ok),
                    status: rawResp.status ?? 0,
                    url: rawResp.url ?? "",
                    text() { return rawResp.text ?? ""; },
                    json() { return JSON.parse(rawResp.text ?? "null"); },
                    html() { return globalThis.Html.parse(rawResp.text ?? ""); }
                };
            }
            globalThis.fetch = function(url, opts = {}) {
                const payload = JSON.stringify({
                    url: String(url),
                    method: opts?.method ?? "GET",
                    headers: opts?.headers ?? {},
                    body: opts?.body ?? null
                });
                return wrapResponse(JSON.parse(globalThis.__native_fetch(payload)));
            };
            globalThis.fetchAll = function(reqs) {
                const normalized = [];
                for (let i = 0; i < reqs.length; i++) {
                    const r = typeof reqs[i] === "string" ? { url: reqs[i] } : reqs[i];
                    normalized.push({
                        url: String(r.url),
                        method: r.method ?? "GET",
                        headers: r.headers ?? {},
                        body: r.body ?? null
                    });
                }
                const arr = JSON.parse(globalThis.__native_fetch_all(JSON.stringify(normalized)));
                const out = [];
                for (let i = 0; i < arr.length; i++) {
                    out.push(wrapResponse(arr[i]));
                }
                return out;
            };
        "#;

        ctx.eval::<(), _>(prelude)
            .map_err(|e| anyhow!("Prelude eval error: {e}"))?;

        let module = Module::declare(ctx.clone(), "main.js", script_code)
            .map_err(|e| anyhow!("Module parse error in main.js: {e}"))?;
        let (evaluated, _promise) = module
            .eval()
            .map_err(|e| anyhow!("Module eval error in main.js: {e}"))?;

        let ns: Object = evaluated.namespace().map_err(|e| anyhow!("Namespace error: {e}"))?;
        let func: Function = ns
            .get(fn_name)
            .map_err(|_| anyhow!("Exported function '{fn_name}' not found in main.js"))?;

        let mut js_args = Vec::with_capacity(args_json.len());
        for raw_arg in args_json {
            let parsed_val: Value = ctx
                .json_parse(raw_arg.as_str())
                .unwrap_or_else(|_| rquickjs::String::from_str(ctx.clone(), raw_arg).unwrap().into_value());
            js_args.push(parsed_val);
        }

        let mut call_args = rquickjs::function::Args::new(ctx.clone(), js_args.len());
        call_args.push_args(js_args)?;
        let ret: Value = func
            .call_arg(call_args)
            .map_err(|e| anyhow!("Error running {fn_name}(): {e}"))?;

        let serialized = ctx
            .json_stringify(ret)?
            .map(|s| s.to_string())
            .transpose()?
            .unwrap_or_else(|| "null".to_string());

        Ok(serialized)
    })?;

    let collected_logs = logs.lock().map(|g| g.clone()).unwrap_or_default();
    Ok(ScriptInvocationResult {
        json_output,
        logs: collected_logs,
    })
}

pub fn ping_scraper() -> String {
    "core-scraper ready".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_es2023_and_dom_null_behavior() {
        let dir = std::env::temp_dir().join("sbook_test_ext");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let manifest = PluginManifest {
            id: Some("demo".to_string()),
            name: "Demo".to_string(),
            author: None,
            version: 1,
            ext_type: ExtensionType::Novel,
            locale: Some("zh".to_string()),
            nsfw: false,
            homepage: None,
            regexp: None,
            network: NetworkConfig::default(),
            config: serde_json::Value::Null,
        };

        let js = r#"
            export function home(page = "1") {
                const doc = Html.parse('<div class="box"><a href="/b/1">Truyện A</a></div>');
                const a = doc.selectFirst("a");
                const missing = doc.selectFirst(".not-exist");
                const title = a?.text() ?? "Không tên";
                const missingAttr = a?.attr("data-id") ?? "no-id";
                const missingNodeText = missing?.text() ?? "null-ok";
                console.log("UA:", UserAgent.current());
                return [{ title, input: missingAttr, note: missingNodeText, page }];
            }
        "#;
        fs::write(dir.join("main.js"), js).unwrap();

        let res = invoke_extension_fn(&dir, &manifest, &HashMap::new(), "home", &[]).unwrap();
        assert!(res.json_output.contains("Truyện A"));
        assert!(res.json_output.contains("no-id"));
        assert!(res.json_output.contains("null-ok"));
        assert_eq!(res.logs.len(), 1);

        let _ = fs::remove_dir_all(&dir);
    }
}