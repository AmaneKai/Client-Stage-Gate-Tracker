use crate::authz;
use crate::config::AppConfig;
use crate::crypto::{validate_image_bytes, validate_pdf_bytes};
use crate::repo;
use crate::state::{AppState, SessionUser};
use axum::Json;
use axum::extract::{Multipart, Path, Query, Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Redirect, Response};
use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};
use domain::AppError;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const ACCESS_COOKIE: &str = "csgt_access_token";
pub const REFRESH_COOKIE: &str = "csgt_refresh_token";
pub const PKCE_VERIFIER_COOKIE: &str = "csgt_pkce_verifier";

pub fn build_pkce_verifier_cookie(verifier: String, is_production: bool) -> Cookie<'static> {
    let mut raw = format!(
        "{PKCE_VERIFIER_COOKIE}={verifier}; Path=/signup-callback; HttpOnly; SameSite=Lax; Max-Age=900"
    );
    if is_production {
        raw.push_str("; Secure");
    }
    Cookie::parse(raw).unwrap_or_else(|_| {
        let mut cookie = Cookie::new(PKCE_VERIFIER_COOKIE, verifier);
        cookie.set_path("/signup-callback");
        cookie.set_http_only(true);
        cookie.set_same_site(SameSite::Lax);
        cookie.set_secure(is_production);
        cookie
    })
}

pub fn build_clear_pkce_verifier_cookie(is_production: bool) -> Cookie<'static> {
    let mut cookie = Cookie::new(PKCE_VERIFIER_COOKIE, "");
    cookie.set_path("/signup-callback");
    cookie.set_http_only(true);
    cookie.set_same_site(SameSite::Lax);
    cookie.set_secure(is_production);
    cookie.make_removal();
    cookie
}

pub fn build_session_cookies(
    access_token: String,
    refresh_token: String,
    is_production: bool,
) -> (Cookie<'static>, Cookie<'static>) {
    let mut access = Cookie::new(ACCESS_COOKIE, access_token);
    access.set_path("/");
    access.set_http_only(true);
    access.set_same_site(SameSite::Lax);
    access.set_secure(is_production);

    let mut refresh = Cookie::new(REFRESH_COOKIE, refresh_token);
    refresh.set_path("/");
    refresh.set_http_only(true);
    refresh.set_same_site(SameSite::Lax);
    refresh.set_secure(is_production);

    (access, refresh)
}

pub fn build_clear_cookies(is_production: bool) -> (Cookie<'static>, Cookie<'static>) {
    let mut access = Cookie::new(ACCESS_COOKIE, "");
    access.set_path("/");
    access.set_http_only(true);
    access.set_same_site(SameSite::Lax);
    access.set_secure(is_production);
    access.make_removal();

    let mut refresh = Cookie::new(REFRESH_COOKIE, "");
    refresh.set_path("/");
    refresh.set_http_only(true);
    refresh.set_same_site(SameSite::Lax);
    refresh.set_secure(is_production);
    refresh.make_removal();

    (access, refresh)
}

/// Builds the full Content-Security-Policy allowing Leptos WASM, Supabase origins, blob PDF embeds, and Google Fonts.
pub fn build_csp(config: &AppConfig) -> String {
    let supabase_origin = config.supabase_origin();
    let mut connect = vec![
        "'self'".to_string(),
        supabase_origin.clone(),
        "wss://*.supabase.co".to_string(),
    ];
    for origin in &config.allowed_connect_origins {
        if !connect.contains(origin) {
            connect.push(origin.clone());
        }
    }

    [
        "default-src 'self'".to_string(),
        "script-src 'self' 'unsafe-inline' 'wasm-unsafe-eval'".to_string(),
        "style-src 'self' 'unsafe-inline' https://fonts.googleapis.com".to_string(),
        format!("img-src 'self' data: blob: {supabase_origin} https://*.supabase.co"),
        "font-src 'self' data: https://fonts.gstatic.com".to_string(),
        format!("connect-src {}", connect.join(" ")),
        format!("object-src 'self' blob: {supabase_origin} https://*.supabase.co"),
        format!("frame-src 'self' blob: {supabase_origin} https://*.supabase.co"),
        "base-uri 'self'".to_string(),
        "form-action 'self'".to_string(),
        "frame-ancestors 'none'".to_string(),
    ]
    .join("; ")
}

/// Middleware emitting real security headers on every response (Bug Fix #7).
pub async fn security_headers_middleware(
    State(state): State<AppState>,
    req: Request,
    next: Next,
) -> Response {
    let mut response = next.run(req).await;
    let headers = response.headers_mut();

    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("origin-when-cross-origin"),
    );
    headers.insert(
        header::STRICT_TRANSPORT_SECURITY,
        HeaderValue::from_static("max-age=63072000; includeSubDomains"),
    );
    if let Ok(csp) = HeaderValue::from_str(&build_csp(&state.config)) {
        headers.insert(header::CONTENT_SECURITY_POLICY, csp);
    }

    response
}

/// Middleware that extracts and verifies Supabase session cookies, auto-refreshing expired tokens.
pub async fn session_middleware(
    State(state): State<AppState>,
    jar: CookieJar,
    mut req: Request,
    next: Next,
) -> Response {
    let path = req.uri().path();
    if path.starts_with("/pkg/")
        || path.starts_with("/assets/")
        || path == "/favicon.ico"
        || path == "/signup-callback"
    {
        req.extensions_mut().insert(None::<SessionUser>);
        return next.run(req).await;
    }

    let mut refreshed_cookies: Option<(Cookie<'static>, Cookie<'static>)> = None;
    let mut session_user: Option<SessionUser> = None;

    if let Some(access_cookie) = jar.get(ACCESS_COOKIE) {
        let token = access_cookie.value().to_string();
        if !token.is_empty() {
            match state.supabase.get_user(&token).await {
                Ok(user) => {
                    session_user = Some(SessionUser {
                        user_id: user.id,
                        email: user.email,
                        access_token: token,
                    });
                }
                Err(_) => {
                    if let Some(refresh_cookie) = jar.get(REFRESH_COOKIE) {
                        let refresh = refresh_cookie.value();
                        if !refresh.is_empty()
                            && let Ok(sess) =
                                state.refresh_dedup.refresh(&state.supabase, refresh).await
                        {
                            session_user = Some(SessionUser {
                                user_id: sess.user.id,
                                email: sess.user.email,
                                access_token: sess.access_token.clone(),
                            });
                            refreshed_cookies = Some(build_session_cookies(
                                sess.access_token,
                                sess.refresh_token,
                                state.config.is_production,
                            ));
                        }
                    }
                }
            }
        }
    }

    req.extensions_mut().insert(session_user);
    let mut response = next.run(req).await;

    if let Some((access, refresh)) = refreshed_cookies {
        let headers = response.headers_mut();
        if let Ok(v) = HeaderValue::from_str(&access.to_string()) {
            headers.append(header::SET_COOKIE, v);
        }
        if let Ok(v) = HeaderValue::from_str(&refresh.to_string()) {
            headers.append(header::SET_COOKIE, v);
        }
    }

    response
}

#[derive(Deserialize)]
pub struct CallbackQuery {
    pub code: Option<String>,
}

/// GET /signup-callback?code=...
pub async fn signup_callback_handler(
    State(state): State<AppState>,
    jar: CookieJar,
    Query(query): Query<CallbackQuery>,
) -> Response {
    let clear_verifier = build_clear_pkce_verifier_cookie(state.config.is_production);
    let append_clear = |resp: &mut Response| {
        if let Ok(v) = HeaderValue::from_str(&clear_verifier.to_string()) {
            resp.headers_mut().append(header::SET_COOKIE, v);
        }
    };

    let Some(code) = query.code.filter(|c| !c.trim().is_empty()) else {
        let mut resp = Redirect::to("/login").into_response();
        append_clear(&mut resp);
        return resp;
    };
    let Some(verifier) = jar
        .get(PKCE_VERIFIER_COOKIE)
        .map(|c| c.value().trim().to_string())
        .filter(|v| !v.is_empty())
    else {
        let mut resp = Redirect::to("/login").into_response();
        append_clear(&mut resp);
        return resp;
    };

    match state
        .supabase
        .exchange_code_for_session(&code, &verifier)
        .await
    {
        Ok(sess) => {
            let (access, refresh) = build_session_cookies(
                sess.access_token,
                sess.refresh_token,
                state.config.is_production,
            );
            let mut resp = Redirect::to("/dashboard").into_response();
            append_clear(&mut resp);
            let headers = resp.headers_mut();
            if let Ok(v) = HeaderValue::from_str(&access.to_string()) {
                headers.append(header::SET_COOKIE, v);
            }
            if let Ok(v) = HeaderValue::from_str(&refresh.to_string()) {
                headers.append(header::SET_COOKIE, v);
            }
            resp
        }
        Err(_) => {
            let mut resp = Redirect::to("/login").into_response();
            append_clear(&mut resp);
            resp
        }
    }
}

#[derive(Serialize)]
pub struct ImageUploadResponse {
    pub urls: Vec<String>,
    pub paths: Vec<String>,
}

#[derive(Serialize)]
struct ErrorBody {
    error: String,
}

fn error_response(err: AppError) -> Response {
    let status = match &err {
        AppError::Unauthorized(_) => StatusCode::UNAUTHORIZED,
        AppError::Forbidden(_) => StatusCode::FORBIDDEN,
        AppError::NotFound(_) => StatusCode::NOT_FOUND,
        AppError::Validation(_) | AppError::BadRequest(_) => StatusCode::BAD_REQUEST,
        AppError::Conflict(_) => StatusCode::CONFLICT,
        AppError::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
    };
    (
        status,
        Json(ErrorBody {
            error: err.message().to_string(),
        }),
    )
        .into_response()
}

/// POST /api/uploads/images — authenticated magic-byte checked image upload with orphan cleanup.
pub async fn upload_images_handler(
    State(state): State<AppState>,
    axum::Extension(session): axum::Extension<Option<SessionUser>>,
    mut multipart: Multipart,
) -> Response {
    if authz::assert_authenticated(session.as_ref()).is_err() {
        return error_response(AppError::unauthorized());
    }

    let mut folder = "tickets".to_string();
    let mut files: Vec<Vec<u8>> = Vec::new();

    while let Ok(Some(field)) = multipart.next_field().await {
        let name = field.name().unwrap_or_default().to_string();
        if name == "folder" {
            if let Ok(val) = field.text().await
                && matches!(val.as_str(), "tickets" | "comments" | "gates" | "issues")
            {
                folder = val;
            }
        } else if name == "file" || name == "files" {
            match field.bytes().await {
                Ok(b) => files.push(b.to_vec()),
                Err(e) => {
                    return error_response(AppError::BadRequest(format!(
                        "Failed reading uploaded image: {e}"
                    )));
                }
            }
        }
    }

    if files.is_empty() {
        return error_response(AppError::BadRequest("No image files provided.".into()));
    }

    let mut validated: Vec<(&'static str, &'static str, Vec<u8>)> = Vec::with_capacity(files.len());
    for bytes in files {
        match validate_image_bytes(&bytes) {
            Ok((mime, ext)) => validated.push((mime, ext, bytes)),
            Err(err) => return error_response(err),
        }
    }

    let mut urls = Vec::with_capacity(validated.len());
    let mut uploaded_paths = Vec::with_capacity(validated.len());

    for (mime, ext, bytes) in validated {
        let path = format!("{folder}/{}.{ext}", Uuid::new_v4());
        match state
            .supabase
            .upload_object("images", &path, mime, bytes, false)
            .await
        {
            Ok(url) => {
                uploaded_paths.push(path);
                urls.push(url);
            }
            Err(err) => {
                let _ = state
                    .supabase
                    .delete_objects("images", &uploaded_paths)
                    .await;
                return error_response(err);
            }
        }
    }

    (
        StatusCode::OK,
        Json(ImageUploadResponse {
            urls,
            paths: uploaded_paths,
        }),
    )
        .into_response()
}

/// POST /api/uploads/contracts/{project_id} — owner-only PDF upload with `%PDF-` magic-byte verification.
pub async fn upload_contract_handler(
    State(state): State<AppState>,
    Path(project_id): Path<Uuid>,
    axum::Extension(session): axum::Extension<Option<SessionUser>>,
    mut multipart: Multipart,
) -> Response {
    let user_id = match authz::assert_authenticated(session.as_ref()) {
        Ok(id) => id,
        Err(e) => return error_response(e),
    };
    if let Err(e) = authz::assert_project_owner(
        &*state.db,
        project_id,
        user_id,
        "Only the Project Owner can upload the contract.",
    )
    .await
    {
        return error_response(e);
    }

    let mut contract_name = String::new();
    let mut file_bytes: Option<Vec<u8>> = None;

    while let Ok(Some(field)) = multipart.next_field().await {
        let name = field.name().unwrap_or_default().to_string();
        if name == "contract_name" {
            if let Ok(val) = field.text().await {
                contract_name = val.trim().to_string();
            }
        } else if name == "file" {
            match field.bytes().await {
                Ok(b) => file_bytes = Some(b.to_vec()),
                Err(e) => {
                    return error_response(AppError::BadRequest(format!(
                        "Failed reading contract PDF: {e}"
                    )));
                }
            }
        }
    }

    let Some(bytes) = file_bytes else {
        return error_response(AppError::BadRequest("No file was provided.".into()));
    };
    if let Err(e) = validate_pdf_bytes(&bytes) {
        return error_response(e);
    }
    if contract_name.is_empty() || contract_name.len() > 100 {
        return error_response(AppError::Validation(
            "Contract name is required and must be 100 characters or less.".into(),
        ));
    }

    let file_path = format!("{project_id}/{}.pdf", Uuid::new_v4());

    // Upload to a unique UUID path first so we never clobber the active PDF before DB commit.
    if let Err(e) = state
        .supabase
        .upload_object("contracts", &file_path, "application/pdf", bytes, false)
        .await
    {
        return error_response(e);
    }

    match repo::contracts::record_uploaded_contract(
        &state.db,
        project_id,
        &contract_name,
        &file_path,
    )
    .await
    {
        Ok((detail, previous_file_path)) => {
            if let Some(old_path) = previous_file_path
                && old_path != file_path
                && repo::contracts::is_safe_contract_path(project_id, &old_path)
            {
                let _ = state
                    .supabase
                    .delete_objects("contracts", &[old_path])
                    .await;
            }
            (StatusCode::OK, Json(detail)).into_response()
        }
        Err(e) => {
            let _ = state
                .supabase
                .delete_objects("contracts", &[file_path])
                .await;
            error_response(e)
        }
    }
}

/// GET /api/contracts/{project_id}/pdf — authorized proxy returning the contract PDF bytes.
pub async fn download_contract_pdf_handler(
    State(state): State<AppState>,
    Path(project_id): Path<Uuid>,
    axum::Extension(session): axum::Extension<Option<SessionUser>>,
) -> Response {
    let user_id = match authz::assert_authenticated(session.as_ref()) {
        Ok(id) => id,
        Err(e) => return error_response(e),
    };
    if let Err(e) = authz::assert_project_access(&*state.db, project_id, user_id).await {
        return error_response(e);
    }

    let file_path = match repo::contracts::get_contract_file_path(&state.db, project_id).await {
        Ok(Some(path)) => path,
        Ok(None) => return error_response(AppError::NotFound("No contract uploaded.".into())),
        Err(e) => return error_response(e),
    };

    match state
        .supabase
        .download_object("contracts", &file_path)
        .await
    {
        Ok(bytes) => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, "application/pdf"),
                (header::CACHE_CONTROL, "private, no-store"),
            ],
            bytes,
        )
            .into_response(),
        Err(e) => error_response(e),
    }
}
