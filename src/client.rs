//! Typed GReader protocol client: ClientLogin, T token, Authorization header,
//! and raw HTTP helpers. Speaks ONLY the GReader protocol over plain HTTP.

use serde::Deserialize;
use std::time::Duration;

/// One HTTP response (status, headers, body) — 4xx/5xx included, never an error.
#[derive(Debug, Clone)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

impl Response {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
    pub fn content_type(&self) -> Option<&str> {
        self.header("content-type")
    }
    pub fn json(&self) -> Result<serde_json::Value, String> {
        serde_json::from_str(&self.body).map_err(|e| {
            format!(
                "invalid JSON body: {e}: {}",
                &self.body[..self.body.len().min(200)]
            )
        })
    }
}

/// GReader API client.
pub struct Client {
    pub base_url: String,
    pub prefix: String,
    pub user: String,
    pub password: String,
    /// Auth token from ClientLogin (`Auth=` line).
    pub auth: Option<String>,
    /// Session token from /reader/api/0/token (T param on writes).
    pub t_token: Option<String>,
    agent: ureq::Agent,
}

#[derive(Debug, Deserialize)]
pub struct LoginInfo {
    pub sid: String,
    pub lsid: String,
    pub auth: String,
}

impl Client {
    pub fn new(base_url: &str, prefix: &str, user: &str, password: &str) -> Self {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(10))
            .timeout_read(Duration::from_secs(60))
            .timeout_write(Duration::from_secs(60))
            .build();
        Client {
            base_url: base_url.trim_end_matches('/').to_string(),
            prefix: if prefix.is_empty() {
                String::new()
            } else {
                format!("/{}", prefix.trim_matches('/'))
            },
            user: user.to_string(),
            password: password.to_string(),
            auth: None,
            t_token: None,
            agent,
        }
    }

    /// Full URL for a GReader path (`/accounts/ClientLogin`, `/reader/api/0/...`).
    pub fn url(&self, path: &str) -> String {
        format!("{}{}{}", self.base_url, self.prefix, path)
    }

    fn call(&self, res: Result<ureq::Response, ureq::Error>) -> Result<Response, String> {
        match res {
            Ok(resp) => Ok(to_response(resp)),
            Err(ureq::Error::Status(code, resp)) => {
                let mut r = to_response(resp);
                r.status = code;
                Ok(r)
            }
            Err(e) => Err(format!("HTTP transport error: {e}")),
        }
    }

    /// Execute a request built by `make`, retrying ONCE on transport errors
    /// (connection reset, unexpected EOF, timeouts) — a flaky hop must not be
    /// reported as a rule error. The write ops used here (edit-tag etc.) are
    /// idempotent, so replaying a POST is safe.
    fn call_t(
        &self,
        make: impl Fn() -> Result<ureq::Response, Box<ureq::Error>>,
    ) -> Result<Response, String> {
        match make() {
            Err(e) if matches!(*e, ureq::Error::Transport(_)) => match make() {
                Err(e) => Err(format!("HTTP transport error after 1 retry: {e}")),
                ok => self.call(ok.map_err(|e| *e)),
            },
            other => self.call(other.map_err(|e| *e)),
        }
    }

    fn with_query(&self, mut req: ureq::Request, query: &[(&str, &str)]) -> ureq::Request {
        for (k, v) in query {
            req = req.query(k, v);
        }
        req
    }

    /// Raw GET (no auth header). `query` may contain repeated keys.
    pub fn get_raw(&self, url: &str, query: &[(&str, &str)]) -> Result<Response, String> {
        self.call_t(|| {
            self.with_query(self.agent.get(url), query)
                .call()
                .map_err(Box::new)
        })
    }

    /// Raw POST form (no auth header). `form` may contain repeated keys.
    pub fn post_form_raw(&self, url: &str, form: &[(&str, &str)]) -> Result<Response, String> {
        self.call_t(|| self.agent.post(url).send_form(form).map_err(Box::new))
    }

    /// Raw POST with a string body and explicit content type.
    pub fn post_body_raw(
        &self,
        url: &str,
        content_type: &str,
        body: &str,
    ) -> Result<Response, String> {
        self.call_t(|| {
            self.agent
                .post(url)
                .set("Content-Type", content_type)
                .send_string(body)
                .map_err(Box::new)
        })
    }

    /// Raw OPTIONS.
    pub fn options_raw(&self, url: &str) -> Result<Response, String> {
        self.call_t(|| self.agent.request("OPTIONS", url).call().map_err(Box::new))
    }

    fn auth_header(&self) -> Result<String, String> {
        let a = self.auth.as_ref().ok_or("not logged in")?;
        Ok(format!("GoogleLogin auth={a}"))
    }

    /// GET on a GReader path with Authorization header. `query` may repeat keys.
    pub fn get(&self, path: &str, query: &[(&str, &str)]) -> Result<Response, String> {
        let auth = self.auth_header()?;
        self.call_t(|| {
            self.with_query(self.agent.get(&self.url(path)), query)
                .set("Authorization", &auth)
                .call()
                .map_err(Box::new)
        })
    }

    /// GET without Authorization header (for AUTH-09/AUTH-11 checks).
    pub fn get_noauth(&self, path: &str, query: &[(&str, &str)]) -> Result<Response, String> {
        self.call_t(|| {
            self.with_query(self.agent.get(&self.url(path)), query)
                .call()
                .map_err(Box::new)
        })
    }

    /// POST form on a GReader path with Authorization header and T token appended.
    pub fn post(
        &self,
        path: &str,
        query: &[(&str, &str)],
        form: &[(&str, &str)],
    ) -> Result<Response, String> {
        let mut all: Vec<(String, String)> = Vec::new();
        if let Some(t) = &self.t_token {
            all.push(("T".to_string(), t.clone()));
        }
        for (k, v) in form {
            all.push(((*k).to_string(), (*v).to_string()));
        }
        let refs: Vec<(&str, &str)> = all.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        let auth = self.auth_header()?;
        self.call_t(|| {
            self.with_query(self.agent.post(&self.url(path)), query)
                .set("Authorization", &auth)
                .send_form(&refs)
                .map_err(Box::new)
        })
    }

    /// POST with Authorization header but WITHOUT adding T.
    pub fn post_no_t(
        &self,
        path: &str,
        query: &[(&str, &str)],
        form: &[(&str, &str)],
    ) -> Result<Response, String> {
        let auth = self.auth_header()?;
        self.call_t(|| {
            self.with_query(self.agent.post(&self.url(path)), query)
                .set("Authorization", &auth)
                .send_form(form)
                .map_err(Box::new)
        })
    }

    /// POST form with T only (no Authorization header) — for AUTH-13 variants.
    pub fn post_t_only(&self, path: &str, form: &[(&str, &str)]) -> Result<Response, String> {
        let mut all: Vec<(String, String)> = Vec::new();
        if let Some(t) = &self.t_token {
            all.push(("T".to_string(), t.clone()));
        }
        for (k, v) in form {
            all.push(((*k).to_string(), (*v).to_string()));
        }
        let refs: Vec<(&str, &str)> = all.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        self.call_t(|| {
            self.agent
                .post(&self.url(path))
                .send_form(&refs)
                .map_err(Box::new)
        })
    }

    /// POST raw body with Authorization header (subscription/import); T in query.
    pub fn post_body(
        &self,
        path: &str,
        content_type: &str,
        body: &str,
    ) -> Result<Response, String> {
        let mut url = self.url(path);
        if let Some(t) = &self.t_token {
            url = format!("{url}?T={}", urlencode(t));
        }
        let auth = self.auth_header()?;
        self.call_t(|| {
            self.agent
                .post(&url)
                .set("Authorization", &auth)
                .set("Content-Type", content_type)
                .send_string(body)
                .map_err(Box::new)
        })
    }

    /// GET with an explicit Authorization header value (custom scheme text).
    pub fn agent_get_with(&self, url: &str, auth_value: &str) -> Result<Response, String> {
        self.call_t(|| {
            self.agent
                .get(url)
                .set("Authorization", auth_value)
                .call()
                .map_err(Box::new)
        })
    }

    /// GET with a lowercase `authorization` header name (AUTH-08 case-insensitivity).
    pub fn agent_get_lowercase(&self, url: &str, auth_value: &str) -> Result<Response, String> {
        self.call_t(|| {
            self.agent
                .get(url)
                .set("authorization", auth_value)
                .call()
                .map_err(Box::new)
        })
    }

    /// GET with Authorization + If-None-Match headers.
    pub fn agent_get_inm(
        &self,
        url: &str,
        auth_value: &str,
        inm: &str,
    ) -> Result<Response, String> {
        self.call_t(|| {
            self.agent
                .get(url)
                .set("Authorization", auth_value)
                .set("If-None-Match", inm)
                .call()
                .map_err(Box::new)
        })
    }

    /// POST a raw body with an explicit Authorization header value.
    pub fn agent_post_body(
        &self,
        url: &str,
        auth_value: &str,
        content_type: &str,
        body: &str,
    ) -> Result<Response, String> {
        self.call_t(|| {
            self.agent
                .post(url)
                .set("Authorization", auth_value)
                .set("Content-Type", content_type)
                .send_string(body)
                .map_err(Box::new)
        })
    }

    /// POST /accounts/ClientLogin with arbitrary Email/Passwd. Returns the raw response.
    pub fn login_raw(
        &self,
        email: &str,
        passwd: &str,
        output_json: bool,
    ) -> Result<Response, String> {
        let mut form: Vec<(&str, &str)> = vec![("Email", email), ("Passwd", passwd)];
        if output_json {
            form.push(("output", "json"));
        }
        self.post_form_raw(&self.url("/accounts/ClientLogin"), &form)
    }

    /// Full login: parses SID/LSID/Auth from the text response.
    pub fn login(&mut self) -> Result<LoginInfo, String> {
        let resp = self.login_raw(&self.user.clone(), &self.password.clone(), false)?;
        if resp.status != 200 {
            return Err(format!("login status {}", resp.status));
        }
        parse_login_text(&resp.body).ok_or_else(|| {
            format!(
                "login body without Auth=: {}",
                &resp.body[..resp.body.len().min(120)]
            )
        })
    }

    /// Fetch the T token from /reader/api/0/token and store it.
    pub fn fetch_token(&mut self) -> Result<String, String> {
        let resp = self.get("/reader/api/0/token", &[])?;
        if resp.status != 200 {
            return Err(format!("token status {}", resp.status));
        }
        let t = resp.body.trim().to_string();
        if t.is_empty() {
            return Err("empty token body".into());
        }
        self.t_token = Some(t.clone());
        Ok(t)
    }
}

fn to_response(resp: ureq::Response) -> Response {
    let status = resp.status();
    let mut headers: Vec<(String, String)> = Vec::new();
    for name in resp.headers_names() {
        if let Some(v) = resp.header(&name) {
            headers.push((name, v.to_string()));
        }
    }
    let body = resp.into_string().unwrap_or_default();
    Response {
        status,
        headers,
        body,
    }
}

/// Parse a ClientLogin text response: lines key=value, split on FIRST '=' (AUTH-02).
pub fn parse_login_text(body: &str) -> Option<LoginInfo> {
    let mut sid = None;
    let mut lsid = None;
    let mut auth = None;
    for line in body.lines() {
        let line = line.trim_end_matches('\r');
        if line.is_empty() {
            continue;
        }
        if let Some(eq) = line.find('=') {
            let (k, v) = (&line[..eq], &line[eq + 1..]);
            match k {
                "SID" => sid = Some(v.to_string()),
                "LSID" => lsid = Some(v.to_string()),
                "Auth" => auth = Some(v.to_string()),
                _ => {}
            }
        }
    }
    Some(LoginInfo {
        sid: sid?,
        lsid: lsid?,
        auth: auth?,
    })
}

pub fn urlencode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn login_text_parses_on_first_eq() {
        let body = "SID=admin/abc=def\nLSID=null\nAuth=admin/xyz==\n";
        let info = parse_login_text(body).unwrap();
        assert_eq!(info.sid, "admin/abc=def");
        assert_eq!(info.lsid, "null");
        assert_eq!(info.auth, "admin/xyz==");
    }

    #[test]
    fn login_text_missing_auth_is_none() {
        assert!(parse_login_text("SID=x\nLSID=y\n").is_none());
    }

    #[test]
    fn urlencode_specials() {
        assert_eq!(urlencode("a b&c=d"), "a%20b%26c%3Dd");
        assert_eq!(urlencode("user/-/state"), "user%2F-%2Fstate");
    }

    #[test]
    fn response_header_lookup_is_case_insensitive() {
        let r = Response {
            status: 200,
            headers: vec![("Content-Type".into(), "application/json".into())],
            body: "{}".into(),
        };
        assert_eq!(r.header("content-type"), Some("application/json"));
        assert_eq!(r.content_type(), Some("application/json"));
        assert_eq!(r.header("x-missing"), None);
    }

    #[test]
    fn response_json_error_mentions_body() {
        let r = Response {
            status: 200,
            headers: vec![],
            body: "not json".into(),
        };
        let e = r.json().unwrap_err();
        assert!(e.contains("invalid JSON body"));
        assert!(e.contains("not json"));
    }

    #[test]
    fn prefix_normalization() {
        let c = Client::new("http://h:1/", "/api/greader.php/", "u", "p");
        assert_eq!(
            c.url("/reader/api/0/token"),
            "http://h:1/api/greader.php/reader/api/0/token"
        );
        let c2 = Client::new("http://h:2", "", "u", "p");
        assert_eq!(
            c2.url("/accounts/ClientLogin"),
            "http://h:2/accounts/ClientLogin"
        );
    }
}
