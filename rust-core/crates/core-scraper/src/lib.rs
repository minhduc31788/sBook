use aes::cipher::{block_padding::Pkcs7, BlockDecryptMut, BlockEncryptMut, KeyIvInit};
use anyhow::{anyhow, Context};
use base64::Engine;
use hmac::{Hmac, Mac};
use md5::Md5;
use reqwest::Client;
use rquickjs::{Context as JsContext, Function, Module, Object, Runtime, Value};
use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use sha1::Sha1;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::time::Duration;

pub const UA_IOS_27: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 27_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/27.0 Mobile/15E148 Safari/604.1";

type Aes128CbcEnc = cbc::Encryptor<aes::Aes128>;
type Aes128CbcDec = cbc::Decryptor<aes::Aes128>;
type Aes256CbcEnc = cbc::Encryptor<aes::Aes256>;
type Aes256CbcDec = cbc::Decryptor<aes::Aes256>;
type Aes128EcbEnc = ecb::Encryptor<aes::Aes128>;
type Aes128EcbDec = ecb::Decryptor<aes::Aes128>;
type Aes256EcbEnc = ecb::Encryptor<aes::Aes256>;
type Aes256EcbDec = ecb::Decryptor<aes::Aes256>;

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
    base64_bytes: String,
}

fn parse_key_or_iv(raw: &str, is_hex: bool) -> anyhow::Result<Vec<u8>> {
    if is_hex {
        hex::decode(raw.trim()).map_err(|e| anyhow!("Hex error: {e}"))
    } else {
        Ok(raw.as_bytes().to_vec())
    }
}

pub fn decode_base64_utf8(input: &str) -> anyhow::Result<String> {
    let raw = base64::engine::general_purpose::STANDARD
        .decode(input.trim())
        .map_err(|e| anyhow!("Base64 error: {e}"))?;
    String::from_utf8(raw).map_err(|e| anyhow!("UTF-8 error: {e}"))
}

pub fn decode_base64_bytes(input: &str) -> anyhow::Result<Vec<u8>> {
    base64::engine::general_purpose::STANDARD
        .decode(input.trim())
        .map_err(|e| anyhow!("Base64 bytes error: {e}"))
}

fn crypto_hash(algo: &str, data: &str, as_hex: bool) -> String {
    let digest: Vec<u8> = match algo.to_lowercase().as_str() {
        "md5" => {
            let mut h = Md5::new();
            h.update(data.as_bytes());
            h.finalize().to_vec()
        }
        "sha1" => {
            let mut h = Sha1::new();
            h.update(data.as_bytes());
            h.finalize().to_vec()
        }
        _ => {
            let mut h = Sha256::new();
            h.update(data.as_bytes());
            h.finalize().to_vec()
        }
    };
    if as_hex {
        hex::encode(digest)
    } else {
        base64::engine::general_purpose::STANDARD.encode(digest)
    }
}

fn crypto_hmac_sha256(key: &str, data: &str, is_hex_key: bool, as_hex: bool) -> anyhow::Result<String> {
    let k = parse_key_or_iv(key, is_hex_key)?;
    let mut mac = Hmac::<Sha256>::new_from_slice(&k).map_err(|e| anyhow!("HMAC key error: {e}"))?;
    mac.update(data.as_bytes());
    let out = mac.finalize().into_bytes();
    if as_hex {
        Ok(hex::encode(out))
    } else {
        Ok(base64::engine::general_purpose::STANDARD.encode(out))
    }
}

fn crypto_aes_decrypt(
    mode: &str,
    cipher_str: &str,
    key_str: &str,
    iv_str: &str,
    input_is_hex: bool,
    key_is_hex: bool,
    iv_is_hex: bool,
) -> anyhow::Result<String> {
    let data = if input_is_hex {
        hex::decode(cipher_str.trim())?
    } else {
        base64::engine::general_purpose::STANDARD.decode(cipher_str.trim())?
    };
    let key = parse_key_or_iv(key_str, key_is_hex)?;
    let iv = parse_key_or_iv(iv_str, iv_is_hex)?;

    let plain: Vec<u8> = match mode.to_uppercase().as_str() {
        "AES-128-CBC" => Aes128CbcDec::new_from_slices(&key, &iv)?
            .decrypt_padded_vec_mut::<Pkcs7>(&data)
            .map_err(|e| anyhow!("AES-128-CBC decrypt error: {e}"))?,
        "AES-256-CBC" => Aes256CbcDec::new_from_slices(&key, &iv)?
            .decrypt_padded_vec_mut::<Pkcs7>(&data)
            .map_err(|e| anyhow!("AES-256-CBC decrypt error: {e}"))?,
        "AES-128-ECB" => Aes128EcbDec::new_from_slice(&key)?
            .decrypt_padded_vec_mut::<Pkcs7>(&data)
            .map_err(|e| anyhow!("AES-128-ECB decrypt error: {e}"))?,
        "AES-256-ECB" => Aes256EcbDec::new_from_slice(&key)?
            .decrypt_padded_vec_mut::<Pkcs7>(&data)
            .map_err(|e| anyhow!("AES-256-ECB decrypt error: {e}"))?,
        other => return Err(anyhow!("Unsupported AES mode: {other}")),
    };

    String::from_utf8(plain).map_err(|e| anyhow!("UTF-8 error after decrypt: {e}"))
}

fn crypto_aes_encrypt(
    mode: &str,
    plain_text: &str,
    key_str: &str,
    iv_str: &str,
    key_is_hex: bool,
    iv_is_hex: bool,
    out_hex: bool,
) -> anyhow::Result<String> {
    let key = parse_key_or_iv(key_str, key_is_hex)?;
    let iv = parse_key_or_iv(iv_str, iv_is_hex)?;

    let enc: Vec<u8> = match mode.to_uppercase().as_str() {
        "AES-128-CBC" => Aes128CbcEnc::new_from_slices(&key, &iv)?
            .encrypt_padded_vec_mut::<Pkcs7>(plain_text.as_bytes()),
        "AES-256-CBC" => Aes256CbcEnc::new_from_slices(&key, &iv)?
            .encrypt_padded_vec_mut::<Pkcs7>(plain_text.as_bytes()),
        "AES-128-ECB" => Aes128EcbEnc::new_from_slice(&key)?
            .encrypt_padded_vec_mut::<Pkcs7>(plain_text.as_bytes()),
        "AES-256-ECB" => Aes256EcbEnc::new_from_slice(&key)?
            .encrypt_padded_vec_mut::<Pkcs7>(plain_text.as_bytes()),
        other => return Err(anyhow!("Unsupported AES mode: {other}")),
    };

    if out_hex {
        Ok(hex::encode(enc))
    } else {
        Ok(base64::engine::general_purpose::STANDARD.encode(enc))
    }
}

fn run_fetch(ua: &str, req: FetchReq) -> FetchResp {
    let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_all().build() else {
        return FetchResp { ok: false, status: 0, text: String::new(), base64_bytes: String::new() };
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
            Ok(resp) => {
                let status = resp.status().as_u16();
                let ok = resp.status().is_success();
                let bytes = resp.bytes().await.unwrap_or_default();
                FetchResp {
                    ok,
                    status,
                    text: String::from_utf8_lossy(&bytes).into_owned(),
                    base64_bytes: base64::engine::general_purpose::STANDARD.encode(&bytes),
                }
            }
            Err(e) => FetchResp { ok: false, status: 0, text: e.to_string(), base64_bytes: String::new() },
        }
    })
}

fn dom_select_first(html_str: &str, css: &str) -> Option<String> {
    let sel = Selector::parse(css).ok()?;
    Html::parse_fragment(html_str).select(&sel).next().map(|el| el.html())
}

fn dom_select_all(html_str: &str, css: &str) -> Vec<String> {
    let Ok(sel) = Selector::parse(css) else { return Vec::new(); };
    Html::parse_fragment(html_str).select(&sel).map(|el| el.html()).collect()
}

fn dom_text(html_str: &str) -> String {
    Html::parse_fragment(html_str).root_element().text().collect::<Vec<_>>().join("")
}

fn dom_attr(html_str: &str, attr_name: &str) -> Option<String> {
    let doc = Html::parse_fragment(html_str);
    for child in doc.root_element().children() {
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
        globals.set("__crypto_hash", Function::new(ctx.clone(), |algo: String, data: String, as_hex: bool| -> String {
            crypto_hash(&algo, &data, as_hex)
        })?)?;
        globals.set("__crypto_hmac_sha256", Function::new(ctx.clone(), |k: String, d: String, kh: bool, ah: bool| -> String {
            crypto_hmac_sha256(&k, &d, kh, ah).unwrap_or_default()
        })?)?;
        globals.set("__crypto_aes_dec", Function::new(ctx.clone(), |m: String, c: String, k: String, iv: String, ih: bool, kh: bool, ivh: bool| -> String {
            crypto_aes_decrypt(&m, &c, &k, &iv, ih, kh, ivh).unwrap_or_default()
        })?)?;
        globals.set("__crypto_aes_enc", Function::new(ctx.clone(), |m: String, p: String, k: String, iv: String, kh: bool, ivh: bool, oh: bool| -> String {
            crypto_aes_encrypt(&m, &p, &k, &iv, kh, ivh, oh).unwrap_or_default()
        })?)?;
        globals.set("__b64_dec", Function::new(ctx.clone(), |s: String| -> String {
            decode_base64_utf8(&s).unwrap_or_default()
        })?)?;
        globals.set("__hex_enc", Function::new(ctx.clone(), |s: String| -> String {
            hex::encode(s.as_bytes())
        })?)?;
        globals.set("__hex_dec", Function::new(ctx.clone(), |s: String| -> String {
            hex::decode(s.trim()).ok().and_then(|b| String::from_utf8(b).ok()).unwrap_or_default()
        })?)?;
        globals.set("__dom_first", Function::new(ctx.clone(), dom_select_first)?)?;
        globals.set("__dom_all", Function::new(ctx.clone(), |h: String, c: String| -> String {
            serde_json::to_string(&dom_select_all(&h, &c)).unwrap_or_else(|_| "[]".to_string())
        })?)?;
        globals.set("__dom_text", Function::new(ctx.clone(), dom_text)?)?;
        globals.set("__dom_attr", Function::new(ctx.clone(), dom_attr)?)?;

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
            globalThis.Crypto = {
                md5(str, hexOut = true) { return globalThis.__crypto_hash("md5", String(str ?? ""), Boolean(hexOut)); },
                sha1(str, hexOut = true) { return globalThis.__crypto_hash("sha1", String(str ?? ""), Boolean(hexOut)); },
                sha256(str, hexOut = true) { return globalThis.__crypto_hash("sha256", String(str ?? ""), Boolean(hexOut)); },
                hmacSha256(key, data, opts = {}) {
                    return globalThis.__crypto_hmac_sha256(
                        String(key ?? ""),
                        String(data ?? ""),
                        Boolean(opts?.keyHex ?? false),
                        Boolean(opts?.hexOut ?? true)
                    );
                },
                aesDecrypt(cipher, key, iv = "", opts = {}) {
                    return globalThis.__crypto_aes_dec(
                        String(opts?.mode ?? "AES-128-CBC"),
                        String(cipher ?? ""),
                        String(key ?? ""),
                        String(iv ?? ""),
                        Boolean(opts?.inputHex ?? false),
                        Boolean(opts?.keyHex ?? false),
                        Boolean(opts?.ivHex ?? false)
                    );
                },
                aesEncrypt(plain, key, iv = "", opts = {}) {
                    return globalThis.__crypto_aes_enc(
                        String(opts?.mode ?? "AES-128-CBC"),
                        String(plain ?? ""),
                        String(key ?? ""),
                        String(iv ?? ""),
                        Boolean(opts?.keyHex ?? false),
                        Boolean(opts?.ivHex ?? false),
                        Boolean(opts?.hexOut ?? false)
                    );
                },
                base64Decode(str) { return globalThis.__b64_dec(String(str ?? "")); },
                hexEncode(str) { return globalThis.__hex_enc(String(str ?? "")); },
                hexDecode(str) { return globalThis.__hex_dec(String(str ?? "")); }
            };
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
                    html() { return globalThis.Html.parse(raw.text ?? ""); },
                    coverBase64() { return raw.base64_bytes ?? ""; }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_crypto_and_dom() {
        let dir = std::env::temp_dir().join("sbook_scraper_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let b64 = base64::engine::general_purpose::STANDARD.encode("abc");
        let js = format!(
            r#"
            export function run() {{
                const doc = Html.parse('<div class="item" data-id="9">Truyen</div>');
                const node = doc.selectFirst(".item");
                const missing = doc.selectFirst(".none");
                return {{
                    decoded: Crypto.base64Decode("{}"),
                    md5Hex: Crypto.md5("abc"),
                    id: node?.attr("data-id") ?? "",
                    noneText: missing?.text() ?? "null"
                }};
            }}
            "#,
            b64
        );
        fs::write(dir.join("main.js"), js).unwrap();

        let plugin = NovelPlugin { id: None, name: "Demo".to_string(), version: 1, user_agent: None };
        let out = invoke_novel_fn(&dir, &plugin, "run", &[]).unwrap();
        assert!(out.contains("\"decoded\":\"abc\""));
        assert!(out.contains("\"noneText\":\"null\""));
        let _ = fs::remove_dir_all(&dir);
    }
}
