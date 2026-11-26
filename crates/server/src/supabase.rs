use crate::config::AppConfig;
use domain::{AppError, AppResult};
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::Arc;
use uuid::Uuid;

#[derive(Clone)]
pub struct SupabaseClient {
    http: Client,
    config: Arc<AppConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SupabaseUser {
    pub id: Uuid,
    pub email: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SupabaseSession {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_in: Option<i64>,
    pub user: SupabaseUser,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SupabaseSignUpResponse {
    pub user: Option<SupabaseUser>,
    pub id: Option<Uuid>,
    pub access_token: Option<String>,
    pub refresh_token: Option<String>,
    pub expires_in: Option<i64>,
}

impl SupabaseSignUpResponse {
    pub fn user_id(&self) -> Option<Uuid> {
        self.user.as_ref().map(|u| u.id).or(self.id)
    }
}

#[derive(Debug, Deserialize)]
struct GoTrueError {
    msg: Option<String>,
    message: Option<String>,
    error_description: Option<String>,
    error: Option<String>,
}

impl GoTrueError {
    fn into_message(self, fallback: &str) -> String {
        self.msg
            .or(self.message)
            .or(self.error_description)
            .or(self.error)
            .unwrap_or_else(|| fallback.to_string())
    }
}

#[derive(Debug, Deserialize)]
struct JwtClaims {
    sub: String,
    exp: Option<usize>,
}

impl SupabaseClient {
    pub fn new(config: Arc<AppConfig>) -> Self {
        let http = Client::builder()
            .timeout(std::time::Duration::from_secs(20))
            .build()
            .expect("Failed to build reqwest client");
        Self { http, config }
    }

    /// Lightweight JWT payload inspection using `jsonwebtoken` (does NOT replace GoTrue verification).
    pub fn inspect_jwt_subject(access_token: &str) -> Option<(Uuid, Option<usize>)> {
        let mut validation = Validation::new(Algorithm::HS256);
        validation.insecure_disable_signature_validation();
        validation.validate_exp = false;
        validation.validate_aud = false;
        let token_data =
            decode::<JwtClaims>(access_token, &DecodingKey::from_secret(&[]), &validation).ok()?;
        let id = Uuid::parse_str(&token_data.claims.sub).ok()?;
        Some((id, token_data.claims.exp))
    }

    pub async fn sign_in_with_password(
        &self,
        email: &str,
        password: &str,
    ) -> AppResult<SupabaseSession> {
        let url = format!(
            "{}/auth/v1/token?grant_type=password",
            self.config.supabase_url
        );
        let resp = self
            .http
            .post(url)
            .header("apikey", &self.config.supabase_anon_key)
            .header("Content-Type", "application/json")
            .json(&serde_json::json!({ "email": email, "password": password }))
            .send()
            .await
            .map_err(|e| AppError::Internal(format!("Auth service unavailable: {e}")))?;

        if !resp.status().is_success() {
            let err: GoTrueError = resp.json().await.unwrap_or(GoTrueError {
                msg: None,
                message: None,
                error_description: None,
                error: None,
            });
            return Err(AppError::Unauthorized(
                err.into_message("Invalid login credentials"),
            ));
        }

        resp.json::<SupabaseSession>()
            .await
            .map_err(|e| AppError::Internal(format!("Failed to parse session response: {e}")))
    }

    pub async fn sign_up(
        &self,
        email: &str,
        password: &str,
        metadata: Value,
        redirect_to: &str,
    ) -> AppResult<SupabaseSignUpResponse> {
        let url = format!(
            "{}/auth/v1/signup?redirect_to={}",
            self.config.supabase_url,
            urlencoding::encode(redirect_to)
        );
        let resp = self
            .http
            .post(url)
            .header("apikey", &self.config.supabase_anon_key)
            .header("Content-Type", "application/json")
            .json(&serde_json::json!({
                "email": email,
                "password": password,
                "data": metadata,
            }))
            .send()
            .await
            .map_err(|e| AppError::Internal(format!("Auth service unavailable: {e}")))?;

        if !resp.status().is_success() {
            let err: GoTrueError = resp.json().await.unwrap_or(GoTrueError {
                msg: None,
                message: None,
                error_description: None,
                error: None,
            });
            return Err(AppError::BadRequest(err.into_message("Failed to sign up.")));
        }

        resp.json::<SupabaseSignUpResponse>()
            .await
            .map_err(|e| AppError::Internal(format!("Failed to parse signup response: {e}")))
    }

    pub async fn get_user(&self, access_token: &str) -> AppResult<SupabaseUser> {
        let url = format!("{}/auth/v1/user", self.config.supabase_url);
        let resp = self
            .http
            .get(url)
            .header("apikey", &self.config.supabase_anon_key)
            .bearer_auth(access_token)
            .send()
            .await
            .map_err(|e| AppError::Internal(format!("Auth verification failed: {e}")))?;

        if !resp.status().is_success() {
            return Err(AppError::unauthorized());
        }

        resp.json::<SupabaseUser>()
            .await
            .map_err(|_| AppError::unauthorized())
    }

    pub async fn refresh_session(&self, refresh_token: &str) -> AppResult<SupabaseSession> {
        let url = format!(
            "{}/auth/v1/token?grant_type=refresh_token",
            self.config.supabase_url
        );
        let resp = self
            .http
            .post(url)
            .header("apikey", &self.config.supabase_anon_key)
            .header("Content-Type", "application/json")
            .json(&serde_json::json!({ "refresh_token": refresh_token }))
            .send()
            .await
            .map_err(|_| AppError::unauthorized())?;

        if !resp.status().is_success() {
            return Err(AppError::unauthorized());
        }

        resp.json::<SupabaseSession>()
            .await
            .map_err(|_| AppError::unauthorized())
    }

    pub async fn exchange_code_for_session(&self, code: &str) -> AppResult<SupabaseSession> {
        let url = format!("{}/auth/v1/token?grant_type=pkce", self.config.supabase_url);
        let resp = self
            .http
            .post(url)
            .header("apikey", &self.config.supabase_anon_key)
            .header("Content-Type", "application/json")
            .json(&serde_json::json!({ "auth_code": code }))
            .send()
            .await
            .map_err(|_| AppError::unauthorized())?;

        if !resp.status().is_success() {
            return Err(AppError::unauthorized());
        }

        resp.json::<SupabaseSession>()
            .await
            .map_err(|_| AppError::unauthorized())
    }

    pub async fn sign_out(&self, access_token: &str) -> AppResult<()> {
        let url = format!("{}/auth/v1/logout?scope=local", self.config.supabase_url);
        let _ = self
            .http
            .post(url)
            .header("apikey", &self.config.supabase_anon_key)
            .bearer_auth(access_token)
            .send()
            .await;
        Ok(())
    }

    // ── Supabase Storage REST API (Service Role) ──────────────────────────────

    pub async fn upload_object(
        &self,
        bucket: &str,
        path: &str,
        content_type: &str,
        bytes: Vec<u8>,
        upsert: bool,
    ) -> AppResult<String> {
        let encoded_path = path
            .split('/')
            .map(|seg| urlencoding::encode(seg).into_owned())
            .collect::<Vec<_>>()
            .join("/");
        let url = format!(
            "{}/storage/v1/object/{bucket}/{encoded_path}",
            self.config.supabase_url
        );

        let resp = self
            .http
            .post(url)
            .header("apikey", &self.config.supabase_service_role_key)
            .bearer_auth(&self.config.supabase_service_role_key)
            .header("Content-Type", content_type)
            .header("cache-control", "3600")
            .header("x-upsert", if upsert { "true" } else { "false" })
            .body(bytes)
            .send()
            .await
            .map_err(|e| AppError::Internal(format!("Storage upload failed: {e}")))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(AppError::Internal(format!(
                "Storage upload failed ({status}): {text}"
            )));
        }

        Ok(self.public_url(bucket, path))
    }

    pub async fn delete_objects(&self, bucket: &str, paths: &[String]) -> AppResult<()> {
        if paths.is_empty() {
            return Ok(());
        }
        let url = format!("{}/storage/v1/object/{bucket}", self.config.supabase_url);
        let resp = self
            .http
            .delete(url)
            .header("apikey", &self.config.supabase_service_role_key)
            .bearer_auth(&self.config.supabase_service_role_key)
            .json(&serde_json::json!({ "prefixes": paths }))
            .send()
            .await
            .map_err(|e| AppError::Internal(format!("Storage delete failed: {e}")))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            tracing::warn!("Storage delete failed ({status}): {text}");
        }
        Ok(())
    }

    pub async fn download_object(&self, bucket: &str, path: &str) -> AppResult<Vec<u8>> {
        let encoded_path = path
            .split('/')
            .map(|seg| urlencoding::encode(seg).into_owned())
            .collect::<Vec<_>>()
            .join("/");
        let url = format!(
            "{}/storage/v1/object/{bucket}/{encoded_path}",
            self.config.supabase_url
        );
        let resp = self
            .http
            .get(url)
            .header("apikey", &self.config.supabase_service_role_key)
            .bearer_auth(&self.config.supabase_service_role_key)
            .send()
            .await
            .map_err(|e| AppError::Internal(format!("Storage download failed: {e}")))?;

        if !resp.status().is_success() {
            return Err(AppError::NotFound("Contract file not found.".into()));
        }

        resp.bytes()
            .await
            .map(|b| b.to_vec())
            .map_err(|e| AppError::Internal(format!("Failed reading file bytes: {e}")))
    }

    pub fn public_url(&self, bucket: &str, path: &str) -> String {
        let encoded_path = path
            .split('/')
            .map(|seg| urlencoding::encode(seg).into_owned())
            .collect::<Vec<_>>()
            .join("/");
        format!(
            "{}/storage/v1/object/public/{bucket}/{encoded_path}",
            self.config.supabase_url
        )
    }
}
