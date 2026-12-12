use crate::models::{
    BookDetail, ChapterItem, ChapterPage, HomeConfig, HomeQuery, PagedBooks, PagedComments,
    PagedToc, PluginMeta, PluginSession, SearchConfig, SearchQuery,
};
use reqwest::blocking::Client;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue, AUTHORIZATION, COOKIE, USER_AGENT};
use rhai::{Dynamic, Engine, Map, Scope};
use scraper::{Html, Selector};
use serde::de::DeserializeOwned;
use std::fs;
use std::path::Path;
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct FetchedResponse {
    pub url: String,
    pub status: u16,
    pub body: String,
}

impl FetchedResponse {
    pub fn html(&mut self) -> String {
        self.body.clone()
    }

    pub fn json(&mut self) -> Dynamic {
        serde_json::from_str::<serde_json::Value>(&self.body)
            .map(json_value_to_dynamic)
            .unwrap_or(Dynamic::UNIT)
    }

    pub fn select_text(&mut self, css_selector: &str) -> Vec<String> {
        let Ok(selector) = Selector::parse(css_selector) else {
            return Vec::new();
        };
        let document = Html::parse_document(&self.body);
        document
            .select(&selector)
            .map(|el| {
                el.text()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .filter(|s| !s.is_empty())
            .collect()
    }

    pub fn select_attr(&mut self, css_selector: &str, attr_name: &str) -> Vec<String> {
        let Ok(selector) = Selector::parse(css_selector) else {
            return Vec::new();
        };
        let document = Html::parse_document(&self.body);
        document
            .select(&selector)
            .filter_map(|el| el.value().attr(attr_name))
            .map(|v| v.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect()
    }
}

fn json_value_to_dynamic(val: serde_json::Value) -> Dynamic {
    match val {
        serde_json::Value::Null => Dynamic::UNIT,
        serde_json::Value::Bool(b) => Dynamic::from(b),
        serde_json::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Dynamic::from(i)
            } else if let Some(u) = n.as_u64() {
                Dynamic::from(u as i64)
            } else if let Some(f) = n.as_f64() {
                Dynamic::from(f)
            } else {
                Dynamic::UNIT
            }
        }
        serde_json::Value::String(s) => Dynamic::from(s),
        serde_json::Value::Array(arr) => {
            let vec: Vec<Dynamic> = arr.into_iter().map(json_value_to_dynamic).collect();
            Dynamic::from(vec)
        }
        serde_json::Value::Object(obj) => {
            let mut map = Map::new();
            for (k, v) in obj {
                map.insert(k.into(), json_value_to_dynamic(v));
            }
            Dynamic::from(map)
        }
    }
}

pub struct PluginScraper {
    pub plugin_id: String,
    pub script: String,
    pub session: PluginSession,
    client: Client,
}

impl PluginScraper {
    pub fn from_plugin_dir<P: AsRef<Path>>(plugin_id: &str, plugin_dir: P) -> Result<Self, String> {
        let dir = plugin_dir.as_ref();
        let script_path = dir.join("plugin.rhai");
        let script = fs::read_to_string(&script_path)
            .map_err(|e| format!("Failed to read plugin.rhai: {e}"))?;

        let session_path = dir.join("session.json");
        let session = fs::read_to_string(&session_path)
            .ok()
            .and_then(|raw| serde_json::from_str::<PluginSession>(&raw).ok())
            .unwrap_or_default();

        Self::new(plugin_id.to_string(), script, session)
    }

    pub fn new(plugin_id: String, script: String, session: PluginSession) -> Result<Self, String> {
        let client = Client::builder()
            .timeout(Duration::from_secs(20))
            .build()
            .map_err(|e| format!("HTTP client error: {e}"))?;

        Ok(Self {
            plugin_id,
            script,
            session,
            client,
        })
    }

    pub fn update_session<P: AsRef<Path>>(
        &mut self,
        session: PluginSession,
        persist_dir: Option<P>,
    ) -> Result<(), String> {
        self.session = session.clone();
        if let Some(dir) = persist_dir {
            fs::create_dir_all(dir.as_ref())
                .map_err(|e| format!("Failed to create plugin dir: {e}"))?;
            let json = serde_json::to_string_pretty(&session)
                .map_err(|e| format!("Session serialize error: {e}"))?;
            fs::write(dir.as_ref().join("session.json"), json)
                .map_err(|e| format!("Session write error: {e}"))?;
        }
        Ok(())
    }

    fn build_headers(&self) -> HeaderMap {
        let mut headers = HeaderMap::new();
        if !self.session.user_agent.trim().is_empty() {
            if let Ok(val) = HeaderValue::from_str(self.session.user_agent.trim()) {
                headers.insert(USER_AGENT, val);
            }
        } else if let Ok(val) = HeaderValue::from_str(
            "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1",
        ) {
            headers.insert(USER_AGENT, val);
        }

        if !self.session.cookies.trim().is_empty() {
            if let Ok(val) = HeaderValue::from_str(self.session.cookies.trim()) {
                headers.insert(COOKIE, val);
            }
        }

        if !self.session.bearer_token.trim().is_empty() {
            let token = self.session.bearer_token.trim();
            let auth_val = if token.to_ascii_lowercase().starts_with("bearer ") {
                token.to_string()
            } else {
                format!("Bearer {token}")
            };
            if let Ok(val) = HeaderValue::from_str(&auth_val) {
                headers.insert(AUTHORIZATION, val);
            }
        }

        if let Ok(name) = HeaderName::from_bytes(b"X-Plugin-Id") {
            if let Ok(val) = HeaderValue::from_str(&self.plugin_id) {
                headers.insert(name, val);
            }
        }

        headers
    }

    fn fetch_sync(&self, url: &str) -> Result<FetchedResponse, String> {
        let headers = self.build_headers();
        let resp = self
            .client
            .get(url)
            .headers(headers)
            .send()
            .map_err(|e| format!("Request failed for {url}: {e}"))?;

        let status = resp.status().as_u16();
        let final_url = resp.url().to_string();
        let body = resp
            .text()
            .map_err(|e| format!("Failed to read body for {url}: {e}"))?;

        if status == 403 || status == 503 {
            return Err(format!(
                "Challenge or access blocked (HTTP {status}) at {final_url}"
            ));
        }

        Ok(FetchedResponse {
            url: final_url,
            status,
            body,
        })
    }

    fn build_engine(&self) -> Engine {
        let mut engine = Engine::new();
        engine.set_max_operations(500_000);

        engine.register_type_with_name::<FetchedResponse>("FetchedResponse");
        engine.register_fn("html", FetchedResponse::html);
        engine.register_fn("json", FetchedResponse::json);
        engine.register_fn("select_text", FetchedResponse::select_text);
        engine.register_fn("select_attr", FetchedResponse::select_attr);

        let client = self.client.clone();
        let headers = self.build_headers();
        engine.register_fn(
            "fetch",
            move |url: &str| -> Result<FetchedResponse, Box<rhai::EvalAltResult>> {
                let resp = client
                    .get(url)
                    .headers(headers.clone())
                    .send()
                    .map_err(|e| format!("Fetch error: {e}"))?;
                let status = resp.status().as_u16();
                let final_url = resp.url().to_string();
                let body = resp.text().map_err(|e| format!("Body read error: {e}"))?;
                if status == 403 || status == 503 {
                    return Err(format!("Blocked (HTTP {status}) at {final_url}").into());
                }
                Ok(FetchedResponse {
                    url: final_url,
                    status,
                    body,
                })
            },
        );

        engine
    }

    fn call_fn<T: DeserializeOwned>(&self, fn_name: &str, args: Vec<Dynamic>) -> Result<T, String> {
        let engine = self.build_engine();
        let ast = engine
            .compile(&self.script)
            .map_err(|e| format!("Rhai compile error: {e}"))?;

        let mut scope = Scope::new();
        let result: Dynamic = engine
            .call_fn(&mut scope, &ast, fn_name, args)
            .map_err(|e| format!("Rhai call '{fn_name}' failed: {e}"))?;

        let json_val: serde_json::Value = rhai::serde::from_dynamic(&result)
            .map_err(|e| format!("Deserialize '{fn_name}' output failed: {e}"))?;

        serde_json::from_value(json_val)
            .map_err(|e| format!("Model parse error for '{fn_name}': {e}"))
    }

    pub fn meta(&self) -> PluginMeta {
        self.call_fn::<PluginMeta>("meta", Vec::new()).unwrap_or_else(|_| PluginMeta {
            id: self.plugin_id.clone(),
            name: self.plugin_id.clone(),
            location: String::new(),
        })
    }

    pub fn home_config(&self) -> HomeConfig {
        self.call_fn("home_config", Vec::new()).unwrap_or_default()
    }

    pub fn home(&self, query: &HomeQuery) -> Result<PagedBooks, String> {
        let mut map = Map::new();
        map.insert("tab_id".into(), Dynamic::from(query.tab_id.clone()));
        map.insert("tab_url".into(), Dynamic::from(query.tab_url.clone()));
        map.insert("filter_id".into(), Dynamic::from(query.filter_id.clone()));
        map.insert("genre_id".into(), Dynamic::from(query.genre_id.clone()));
        map.insert("page".into(), Dynamic::from(query.page.clone()));
        self.call_fn("home", vec![Dynamic::from(map)])
    }

    pub fn search_config(&self) -> SearchConfig {
        self.call_fn("search_config", Vec::new()).unwrap_or_default()
    }

    pub fn search(&self, query: &SearchQuery) -> Result<PagedBooks, String> {
        let mut map = Map::new();
        map.insert("query".into(), Dynamic::from(query.query.clone()));
        map.insert("search_by".into(), Dynamic::from(query.search_by.clone()));
        map.insert("genre_id".into(), Dynamic::from(query.genre_id.clone()));
        map.insert("page".into(), Dynamic::from(query.page.clone()));
        self.call_fn("search", vec![Dynamic::from(map)])
    }

    pub fn detail(&self, url: &str) -> Result<BookDetail, String> {
        self.call_fn("detail", vec![Dynamic::from(url.to_string())])
    }

    pub fn toc(&self, url: &str, page: Option<String>) -> Result<PagedToc, String> {
        let arg_u = Dynamic::from(url.to_string());
        let arg_p = Dynamic::from(page.unwrap_or_default());
        if let Ok(paged) = self.call_fn::<PagedToc>("toc", vec![arg_u.clone(), arg_p.clone()]) {
            return Ok(paged);
        }
        let flat: Vec<ChapterItem> = self.call_fn("toc", vec![arg_u, arg_p])?;
        Ok(PagedToc {
            volumes: Vec::new(),
            chapters: flat,
            next_page: None,
        })
    }

    pub fn comment(&self, url: &str, page: Option<String>) -> Result<PagedComments, String> {
        let arg_u = Dynamic::from(url.to_string());
        let arg_p = Dynamic::from(page.unwrap_or_default());
        self.call_fn("comment", vec![arg_u, arg_p])
    }

    pub fn chap(&self, url: &str) -> Result<ChapterPage, String> {
        self.call_fn("chap", vec![Dynamic::from(url.to_string())])
    }

    pub fn probe_url(&self, url: &str) -> Result<u16, String> {
        let r = self.fetch_sync(url)?;
        Ok(r.status)
    }
}
