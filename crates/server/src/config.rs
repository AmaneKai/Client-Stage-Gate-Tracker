use domain::{AppError, AppResult};
use serde::Deserialize;
use url::Url;

const DEV_INVITE_PEPPER: &str = "dev-client-invite-pepper-change-me";

#[derive(Debug, Clone, Deserialize)]
struct RawEnvConfig {
    pub database_url: String,

    #[serde(rename = "next_public_supabase_url")]
    pub supabase_url: String,

    #[serde(rename = "next_public_supabase_anon_key")]
    pub supabase_anon_key: String,

    pub supabase_service_role_key: String,

    #[serde(default)]
    pub client_invite_pepper: Option<String>,

    #[serde(rename = "next_public_site_url", default)]
    pub site_url: Option<String>,

    #[serde(rename = "next_public_allowed_connect_origins", default)]
    pub allowed_connect_origins: Option<String>,

    #[serde(default)]
    pub port: Option<u16>,

    #[serde(default)]
    pub node_env: Option<String>,

    #[serde(default)]
    pub app_env: Option<String>,
}

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub database_url: String,
    pub supabase_url: String,
    pub supabase_anon_key: String,
    pub supabase_service_role_key: String,
    pub client_invite_pepper: String,
    pub site_url: String,
    pub allowed_connect_origins: Vec<String>,
    pub port: u16,
    pub is_production: bool,
}

impl AppConfig {
    /// Fail-fast typed environment validation using exact legacy `.env` keys.
    pub fn from_env() -> AppResult<Self> {
        let _ = dotenvy::dotenv();
        let raw: RawEnvConfig = envy::from_env().map_err(|e| {
            AppError::Internal(format!("Invalid or missing environment configuration: {e}"))
        })?;

        let is_production = matches!(
            raw.node_env.as_deref().or(raw.app_env.as_deref()),
            Some("production")
        );

        let supabase_url = raw.supabase_url.trim().trim_end_matches('/').to_string();
        Url::parse(&supabase_url).map_err(|_| {
            AppError::Internal("NEXT_PUBLIC_SUPABASE_URL must be a valid URL".into())
        })?;

        let client_invite_pepper = match raw
            .client_invite_pepper
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
        {
            Some(p) => p,
            None if is_production => {
                return Err(AppError::Internal(
                    "CLIENT_INVITE_PEPPER must be set in production — invite codes cannot be hashed without it."
                        .into(),
                ));
            }
            None => {
                tracing::warn!(
                    "CLIENT_INVITE_PEPPER is not set — using development pepper. Set it in production!"
                );
                DEV_INVITE_PEPPER.to_string()
            }
        };

        let port = raw.port.unwrap_or(3000);
        let site_url = raw
            .site_url
            .map(|s| s.trim().trim_end_matches('/').to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("http://localhost:{port}"));

        let allowed_connect_origins = raw
            .allowed_connect_origins
            .unwrap_or_default()
            .split(',')
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .filter_map(to_origin)
            .collect();

        Ok(Self {
            database_url: raw.database_url,
            supabase_url,
            supabase_anon_key: raw.supabase_anon_key,
            supabase_service_role_key: raw.supabase_service_role_key,
            client_invite_pepper,
            site_url,
            allowed_connect_origins,
            port,
            is_production,
        })
    }

    pub fn supabase_origin(&self) -> String {
        to_origin(&self.supabase_url).unwrap_or_else(|| "https://*.supabase.co".to_string())
    }
}

pub fn to_origin(value: &str) -> Option<String> {
    let url = Url::parse(value).ok()?;
    let scheme = url.scheme();
    let host = url.host_str()?;
    match url.port() {
        Some(port) => Some(format!("{scheme}://{host}:{port}")),
        None => Some(format!("{scheme}://{host}")),
    }
}
