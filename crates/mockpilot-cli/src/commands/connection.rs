use anyhow::{bail, Context, Result};
use clap::Args;
use reqwest::{header, Client, Url};
use std::time::Duration;

#[derive(Args)]
pub struct AdminConnection {
    /// Admin API origin or reverse-proxy base URL
    #[arg(
        long,
        env = "MOCKPILOT_ADMIN_URL",
        default_value = "http://127.0.0.1:8081"
    )]
    pub admin_url: String,
    /// Admin API key; prefer the environment variable to shell history
    #[arg(long, env = "MOCKPILOT_ADMIN_API_KEY", hide_env_values = true)]
    pub admin_api_key: Option<String>,
    /// Request timeout in seconds
    #[arg(long, default_value = "30")]
    pub timeout_secs: u64,
}

impl AdminConnection {
    pub fn request(&self, method: reqwest::Method, path: &str) -> Result<reqwest::RequestBuilder> {
        let base = Url::parse(&self.admin_url).context("Invalid admin URL")?;
        if !matches!(base.scheme(), "http" | "https")
            || base.host_str().is_none()
            || !base.username().is_empty()
            || base.password().is_some()
            || base.query().is_some()
            || base.fragment().is_some()
        {
            bail!("Admin URL must use HTTP(S) without credentials, query or fragment");
        }
        if self.timeout_secs == 0 {
            bail!("timeout-secs must be greater than zero");
        }
        let client = Client::builder()
            .timeout(Duration::from_secs(self.timeout_secs))
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        let mut request = client.request(
            method,
            format!("{}{}", base.as_str().trim_end_matches('/'), path),
        );
        if let Some(key) = &self.admin_api_key {
            if key.is_empty() {
                bail!("Admin API key must not be empty");
            }
            let mut value =
                header::HeaderValue::from_str(key).context("Invalid admin API key header")?;
            value.set_sensitive(true);
            request = request.header("X-API-Key", value);
        }
        Ok(request)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn custom_origin_prefix_and_key_are_applied() {
        let connection = AdminConnection {
            admin_url: "http://127.0.0.1:9191/admin/".into(),
            admin_api_key: Some("fixture-key".into()),
            timeout_secs: 3,
        };
        let request = connection
            .request(reqwest::Method::GET, "/stubs")
            .unwrap()
            .build()
            .unwrap();
        assert_eq!(request.url().as_str(), "http://127.0.0.1:9191/admin/stubs");
        assert_eq!(request.headers()["X-API-Key"], "fixture-key");
        assert!(request.headers()["X-API-Key"].is_sensitive());
        assert_eq!(request.timeout(), None); // timeout belongs to the client
    }
    #[test]
    fn invalid_connection_settings_fail_before_network_access() {
        for url in [
            "file:///tmp/admin",
            "http://user:secret@localhost",
            "http://localhost?key=secret",
        ] {
            let connection = AdminConnection {
                admin_url: url.into(),
                admin_api_key: None,
                timeout_secs: 3,
            };
            assert!(connection.request(reqwest::Method::GET, "/stubs").is_err());
        }
        let connection = AdminConnection {
            admin_url: "http://localhost".into(),
            admin_api_key: None,
            timeout_secs: 0,
        };
        assert!(connection.request(reqwest::Method::GET, "/stubs").is_err());
    }
}
