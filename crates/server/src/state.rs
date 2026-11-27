use crate::config::AppConfig;
use crate::supabase::{SupabaseClient, SupabaseSession};
use domain::AppResult;
use sea_orm::DatabaseConnection;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{Mutex, watch};
use uuid::Uuid;

const REFRESH_CACHE_TTL: Duration = Duration::from_secs(15);

type RefreshResultRx = watch::Receiver<Option<Result<SupabaseSession, ()>>>;

/// Coalesces concurrent Supabase refresh-token requests for the same token so parallel
/// requests do not trigger refresh-token reuse revocation.
#[derive(Clone, Default)]
pub struct RefreshDeduplicator {
    inflight: Arc<Mutex<HashMap<String, RefreshResultRx>>>,
    completed: Arc<Mutex<HashMap<String, (Instant, SupabaseSession)>>>,
}

impl RefreshDeduplicator {
    pub fn new() -> Self {
        Self::default()
    }

    pub async fn refresh(
        &self,
        supabase: &SupabaseClient,
        refresh_token: &str,
    ) -> AppResult<SupabaseSession> {
        let now = Instant::now();
        {
            let mut done = self.completed.lock().await;
            done.retain(|_, (ts, _)| now.duration_since(*ts) < REFRESH_CACHE_TTL);
            if let Some((_, sess)) = done.get(refresh_token) {
                return Ok(sess.clone());
            }
        }

        let (tx, maybe_waiter) = {
            let mut map = self.inflight.lock().await;
            if let Some(rx) = map.get(refresh_token) {
                (None, Some(rx.clone()))
            } else {
                let done = self.completed.lock().await;
                if let Some((ts, sess)) = done.get(refresh_token)
                    && now.duration_since(*ts) < REFRESH_CACHE_TTL
                {
                    return Ok(sess.clone());
                }
                let (tx, rx) = watch::channel(None);
                map.insert(refresh_token.to_string(), rx);
                (Some(tx), None)
            }
        };

        if let Some(mut rx) = maybe_waiter {
            let outcome = rx
                .wait_for(|v| v.is_some())
                .await
                .ok()
                .and_then(|guard| guard.clone());
            return match outcome {
                Some(Ok(sess)) => Ok(sess),
                _ => Err(domain::AppError::unauthorized()),
            };
        }

        let result = supabase.refresh_session(refresh_token).await;

        if let Ok(ref sess) = result {
            let mut done = self.completed.lock().await;
            done.insert(refresh_token.to_string(), (Instant::now(), sess.clone()));
        }

        {
            let mut map = self.inflight.lock().await;
            map.remove(refresh_token);
        }

        if let Some(tx) = tx {
            let _ = tx.send(Some(result.as_ref().cloned().map_err(|_| ())));
        }

        result
    }
}

#[derive(Clone)]
pub struct AppState {
    pub db: Arc<DatabaseConnection>,
    pub config: Arc<AppConfig>,
    pub supabase: SupabaseClient,
    pub refresh_dedup: RefreshDeduplicator,
}

#[derive(Debug, Clone)]
pub struct SessionUser {
    pub user_id: Uuid,
    pub email: Option<String>,
    pub access_token: String,
}
