//! Talking to the slate server. Every request carries the token as
//! `Authorization: Bearer …`; the login proxy in front of slate checks it
//! and tells slate who is calling. Redirects are never followed: a redirect
//! means the proxy wants a browser sign-in, which for the CLI means a
//! missing or bad token.

use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;
use ureq::tls::{RootCerts, TlsConfig};

/// Why a request failed. `Auth` gets its own exit code so scripts can tell
/// "sign in again" from everything else.
#[derive(Debug)]
pub enum Error {
    Auth(String),
    Api {
        status: u16,
        code: String,
        message: String,
    },
    Network(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Auth(m) | Error::Network(m) => f.write_str(m),
            Error::Api { message, .. } => f.write_str(message),
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;

pub struct Client {
    agent: ureq::Agent,
    pub url: String,
    token: Option<String>,
}

impl Client {
    pub fn new(url: &str, token: Option<String>) -> Self {
        #[allow(deprecated)] // ring has no post-quantum key exchange yet; fine here.
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let tls = TlsConfig::builder()
            .unversioned_rustls_crypto_provider(provider)
            .root_certs(RootCerts::PlatformVerifier)
            .build();
        let agent = ureq::Agent::config_builder()
            .tls_config(tls)
            .max_redirects(0)
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(10)))
            .timeout_global(Some(Duration::from_secs(60)))
            .user_agent(concat!("slate-cli/", env!("CARGO_PKG_VERSION")))
            .build()
            .into();
        Client {
            agent,
            url: url.trim_end_matches('/').to_owned(),
            token,
        }
    }

    pub fn get(&self, path: &str) -> Result<Value> {
        self.send("GET", path, None)
    }

    pub fn post(&self, path: &str, body: &Value) -> Result<Value> {
        self.send("POST", path, Some(body))
    }

    pub fn patch(&self, path: &str, body: &Value) -> Result<Value> {
        self.send("PATCH", path, Some(body))
    }

    pub fn put(&self, path: &str, body: &Value) -> Result<Value> {
        self.send("PUT", path, Some(body))
    }

    pub fn delete(&self, path: &str) -> Result<Value> {
        self.send("DELETE", path, None)
    }

    /// Runs one of the server's agent tools (POST /mcp, tools/call) and
    /// returns its JSON answer. For changes only a tool makes in one write.
    pub fn tool(&self, name: &str, args: &Value) -> Result<Value> {
        let out = self.post(
            "/mcp",
            &serde_json::json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "tools/call",
                "params": { "name": name, "arguments": args },
            }),
        )?;
        tool_answer(&out)
    }

    /// POSTs a file as it is, however long that takes.
    pub fn send_file(&self, path: &str, file: std::fs::File) -> Result<Value> {
        let req = self
            .request("POST", path)?
            .header("accept", "application/json")
            .header("content-type", "application/octet-stream")
            .body(file)
            .map_err(|e| Error::Network(e.to_string()))?;
        let req = self
            .agent
            .configure_request(req)
            .timeout_global(None)
            .timeout_recv_response(Some(Duration::from_secs(60)))
            .build();
        self.read(self.agent.run(req))
    }

    /// Writes what's at `path` to `to`, however long that takes.
    pub fn save_file(&self, path: &str, to: &mut dyn std::io::Write) -> Result<()> {
        let req = self
            .request("GET", path)?
            .body(())
            .map_err(|e| Error::Network(e.to_string()))?;
        let req = self
            .agent
            .configure_request(req)
            .timeout_global(None)
            .timeout_recv_response(Some(Duration::from_secs(60)))
            .build();
        let res = self.agent.run(req);
        if !matches!(&res, Ok(r) if r.status() == 200) {
            return self.read(res).map(|_| ());
        }
        let mut body = res.map_err(|e| Error::Network(e.to_string()))?.into_body();
        std::io::copy(&mut body.as_reader(), to)
            .and_then(|_| to.flush())
            .map_err(|e| Error::Network(format!("saving it: {e}")))
    }

    fn request(&self, method: &str, path: &str) -> Result<ureq::http::request::Builder> {
        check_url(&self.url).map_err(Error::Network)?;
        let Some(token) = &self.token else {
            return Err(Error::Auth("not signed in: run `slate login`".into()));
        };
        Ok(ureq::http::Request::builder()
            .method(method)
            .uri(format!("{}{path}", self.url))
            .header("authorization", format!("Bearer {token}")))
    }

    fn send(&self, method: &str, path: &str, body: Option<&Value>) -> Result<Value> {
        let req = self
            .request(method, path)?
            .header("accept", "application/json");
        self.read(match body {
            Some(b) => self.agent.run(
                req.header("content-type", "application/json")
                    .body(b.to_string())
                    .map_err(|e| Error::Network(e.to_string()))?,
            ),
            None => self
                .agent
                .run(req.body(()).map_err(|e| Error::Network(e.to_string()))?),
        })
    }

    fn read(
        &self,
        res: std::result::Result<ureq::http::Response<ureq::Body>, ureq::Error>,
    ) -> Result<Value> {
        let mut res = res.map_err(|e| Error::Network(format!("can't reach {}: {e}", self.url)))?;
        let status = res.status().as_u16();
        let content_type = res
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        let text = res
            .body_mut()
            .with_config()
            .limit(64 * 1024 * 1024)
            .read_to_string()
            .map_err(|e| Error::Network(format!("reading the answer from {}: {e}", self.url)))?;
        answer(&self.url, status, content_type.as_deref(), &text)
    }
}

/// The token goes in every request, so the server must be https. Plain
/// http is fine only to this computer, as when running slate locally.
fn check_url(url: &str) -> std::result::Result<(), String> {
    if url.is_empty() {
        return Err(
            "no slate server set: run `slate login --url https://…`, or set SLATE_URL".into(),
        );
    }
    let uri: ureq::http::Uri = url
        .parse()
        .map_err(|_| format!("{url} isn't a valid server address"))?;
    let host = uri.host().unwrap_or_default();
    let scheme = uri.scheme_str().unwrap_or_default().to_ascii_lowercase();
    if scheme == "https" && !host.is_empty() {
        return Ok(());
    }
    let ip = host.trim_start_matches('[').trim_end_matches(']');
    let loopback = host.eq_ignore_ascii_case("localhost")
        || ip
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback());
    if scheme == "http" && loopback {
        return Ok(());
    }
    Err(format!(
        "won't use {url}: the server address must start with https://, \
         or your token would be sent in the clear (http is allowed only for localhost)"
    ))
}

/// Reads an answer. A success must be slate's JSON: a Wi-Fi sign-in page or
/// a misrouted proxy answers 200 with a web page, which isn't success.
fn answer(url: &str, status: u16, content_type: Option<&str>, text: &str) -> Result<Value> {
    let json: Option<Value> = serde_json::from_str(text).ok();
    if !(200..300).contains(&status) {
        return Err(error_for(status, json.as_ref()));
    }
    if status == 204 {
        return Ok(Value::Null);
    }
    let media = content_type
        .and_then(|c| c.split(';').next())
        .map(|c| c.trim().to_ascii_lowercase())
        .unwrap_or_default();
    if media != "application/json" && !media.ends_with("+json") {
        let what = match media.as_str() {
            "text/html" => "a web page",
            "" => "of no stated type",
            m => m,
        };
        return Err(Error::Network(format!(
            "the answer from {url} was {what}, not slate's data: \
             check the server address, or sign in to the network first"
        )));
    }
    json.ok_or_else(|| Error::Network(format!("the answer from {url} wasn't valid JSON")))
}

/// A tool call's answer: the tool's JSON, or its error as an API error.
fn tool_answer(out: &Value) -> Result<Value> {
    let failed = |message: String| Error::Api {
        status: 200,
        code: "tool_error".into(),
        message,
    };
    if let Some(e) = out.get("error") {
        return Err(failed(
            e["message"]
                .as_str()
                .unwrap_or("the tool call failed")
                .into(),
        ));
    }
    let text = out["result"]["content"][0]["text"]
        .as_str()
        .unwrap_or_default();
    if out["result"]["isError"] == true {
        return Err(failed(text.into()));
    }
    serde_json::from_str(text)
        .map_err(|_| Error::Network("the tool's answer wasn't valid JSON".into()))
}

fn error_for(status: u16, json: Option<&Value>) -> Error {
    let field = |k: &str| json.and_then(|j| j["error"][k].as_str()).map(str::to_owned);
    match status {
        300..=399 | 401 => Error::Auth(
            "the server didn't accept your token: run `slate login` with a new one".into(),
        ),
        403 => Error::Auth(
            field("message").unwrap_or_else(|| "this token isn't allowed to do that".into()),
        ),
        // The one answer a server from before /api/v2 has for every path here.
        404 if field("message").as_deref() == Some("no such endpoint") => Error::Api {
            status,
            code: "old_server".into(),
            message: "this slate server is older than this command: update the server first".into(),
        },
        _ => Error::Api {
            status,
            code: field("code").unwrap_or_else(|| "http_error".into()),
            message: field("message").unwrap_or_else(|| format!("the server answered {status}")),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn tool_answers() {
        let ok = json!({"result": {"content": [{"type": "text", "text": "{\"a\": 1}"}], "isError": false}});
        assert_eq!(tool_answer(&ok).unwrap(), json!({"a": 1}));
        let bad = json!({"result": {"content": [{"type": "text", "text": "no area \"x\""}], "isError": true}});
        assert_eq!(tool_answer(&bad).unwrap_err().to_string(), "no area \"x\"");
        let rpc = json!({"error": {"code": -32602, "message": "unknown tool"}});
        assert_eq!(tool_answer(&rpc).unwrap_err().to_string(), "unknown tool");
    }

    #[test]
    fn errors_read_the_servers_json() {
        let e = error_for(
            422,
            Some(&json!({"error": {"code": "invalid_value", "message": "priority must be 0-4"}})),
        );
        assert!(
            matches!(&e, Error::Api { status: 422, code, .. } if code == "invalid_value"),
            "{e:?}"
        );
        assert_eq!(e.to_string(), "priority must be 0-4");
        assert_eq!(error_for(502, None).to_string(), "the server answered 502");
    }

    #[test]
    fn only_https_or_loopback_servers() {
        for ok in [
            "https://slate.example.com",
            "HTTPS://slate.example.com:8443",
            "http://localhost:3000",
            "http://127.0.0.1:41234",
            "http://[::1]:8080",
        ] {
            assert!(check_url(ok).is_ok(), "{ok}");
        }
        for bad in [
            "http://slate.example.com",
            "http://192.168.1.5:3000",
            "http://localhost.example.com",
            "ftp://slate.example.com",
            "slate.example.com",
            "not a url",
        ] {
            assert!(check_url(bad).is_err(), "{bad}");
        }
        assert!(
            check_url("http://slate.example.com")
                .unwrap_err()
                .contains("sent in the clear")
        );
    }

    #[test]
    fn successes_must_be_json() {
        let url = "https://slate.test";
        let ok = answer(
            url,
            200,
            Some("application/json; charset=utf-8"),
            r#"{"a":1}"#,
        );
        assert_eq!(ok.unwrap(), json!({"a": 1}));
        assert_eq!(answer(url, 204, None, "").unwrap(), Value::Null);

        let page = answer(
            url,
            200,
            Some("text/html"),
            "<html>Sign in to the Wi-Fi</html>",
        );
        let e = page.unwrap_err();
        assert!(matches!(e, Error::Network(_)), "{e:?}");
        assert!(
            e.to_string().contains("was a web page, not slate's data"),
            "{e}"
        );

        assert!(answer(url, 200, None, r#"{"a":1}"#).is_err());
        assert!(answer(url, 201, Some("text/plain"), "ok").is_err());
        assert!(answer(url, 200, Some("application/json"), "<html>").is_err());
    }

    #[test]
    fn sign_in_pages_mean_a_bad_token() {
        for status in [302, 303, 401] {
            assert!(
                matches!(error_for(status, None), Error::Auth(_)),
                "{status}"
            );
        }
        let e = error_for(
            403,
            Some(&json!({"error": {"message": "this token is read-only"}})),
        );
        assert_eq!(e.to_string(), "this token is read-only");
    }
}
