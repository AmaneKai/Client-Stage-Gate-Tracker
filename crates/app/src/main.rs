#[cfg(feature = "ssr")]
fn main() {
    // Run the Tokio event loop on a single thread with a 16 MiB stack so Leptos SSR
    // `SendWrapper` values (from `new_local` / `leptos-use`) are always dropped on
    // their creating thread and deeply nested `tachys` debug frames never overflow.
    std::thread::Builder::new()
        .name("csgt-server".into())
        .stack_size(16 * 1024 * 1024)
        .spawn(|| {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("Failed to build Tokio runtime")
                .block_on(async_main());
        })
        .expect("Failed to spawn server thread")
        .join()
        .expect("Server thread panicked");
}

#[cfg(feature = "ssr")]
async fn async_main() {
    use app::{App, shell};
    use axum::extract::{DefaultBodyLimit, Request, State};
    use axum::middleware;
    use axum::response::IntoResponse;
    use axum::routing::{get, post};
    use axum::{Extension, Router};
    use leptos::prelude::*;
    use leptos_axum::{LeptosRoutes, generate_route_list, handle_server_fns_with_context};
    use server::{AppConfig, AppState, SessionUser, db, http, supabase::SupabaseClient};
    use std::sync::Arc;
    use tower_http::compression::CompressionLayer;
    use tower_http::trace::TraceLayer;
    use tracing_subscriber::EnvFilter;

    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let config = Arc::new(AppConfig::from_env().expect("Failed to load application config"));
    let db_conn = Arc::new(
        db::connect_db(&config.database_url)
            .await
            .expect("Failed to connect to PostgreSQL"),
    );
    let supabase = SupabaseClient::new(config.clone());
    let app_state = AppState {
        db: db_conn,
        config: config.clone(),
        supabase,
        refresh_dedup: server::state::RefreshDeduplicator::new(),
    };

    let conf = get_configuration(None).expect("Failed to read Leptos configuration");
    let mut leptos_options = conf.leptos_options;
    let addr = std::net::SocketAddr::from(([0, 0, 0, 0], config.port));
    leptos_options.site_addr = addr;

    let routes = generate_route_list(App);

    async fn server_fn_handler(
        State(state): State<AppState>,
        Extension(session): Extension<Option<SessionUser>>,
        req: Request,
    ) -> impl IntoResponse {
        handle_server_fns_with_context(
            move || {
                provide_context(state.clone());
                provide_context(session.clone());
            },
            req,
        )
        .await
    }

    async fn leptos_routes_handler(
        State(state): State<AppState>,
        State(leptos_options): State<LeptosOptions>,
        Extension(session): Extension<Option<SessionUser>>,
        req: Request,
    ) -> impl IntoResponse {
        let path = req.uri().path();
        if path == "/" {
            let target = match &session {
                None => "/login",
                Some(sess) => {
                    match server::repo::auth_profile::get_profile_dto(&state.db, sess.user_id).await
                    {
                        Ok(p) if p.is_client() => "/dashboard",
                        Ok(_) => "/projects",
                        Err(_) => "/login",
                    }
                }
            };
            return axum::response::Redirect::temporary(target).into_response();
        }
        let is_public = path == "/login"
            || path.starts_with("/signup")
            || path.starts_with("/pkg/")
            || path.starts_with("/assets/")
            || path == "/favicon.ico";
        if session.is_none() && !is_public {
            return axum::response::Redirect::temporary("/login").into_response();
        }
        let opts_for_shell = leptos_options.clone();
        let handler = leptos_axum::render_route_with_context(
            generate_route_list(App),
            move || {
                provide_context(state.clone());
                provide_context(session.clone());
            },
            move || shell(opts_for_shell.clone()),
        );
        handler(State(leptos_options), req).await.into_response()
    }

    #[derive(Clone, axum::extract::FromRef)]
    struct CombinedState {
        app_state: AppState,
        leptos_options: LeptosOptions,
    }

    let combined = CombinedState {
        app_state: app_state.clone(),
        leptos_options: leptos_options.clone(),
    };

    let router = Router::new()
        .route("/signup-callback", get(http::signup_callback_handler))
        .route(
            "/api/uploads/images",
            post(http::upload_images_handler).layer(DefaultBodyLimit::max(25 * 1024 * 1024)),
        )
        .route(
            "/api/uploads/contracts/{project_id}",
            post(http::upload_contract_handler).layer(DefaultBodyLimit::max(20 * 1024 * 1024)),
        )
        .route(
            "/api/contracts/{project_id}/pdf",
            get(http::download_contract_pdf_handler),
        )
        .route(
            "/api/{*fn_name}",
            post(server_fn_handler).get(server_fn_handler),
        )
        .leptos_routes_with_handler(routes, get(leptos_routes_handler))
        .fallback(leptos_axum::file_and_error_handler::<CombinedState, _>(
            shell,
        ))
        .with_state(combined)
        .layer(middleware::from_fn_with_state(
            app_state.clone(),
            http::session_middleware,
        ))
        .layer(middleware::from_fn_with_state(
            app_state,
            http::security_headers_middleware,
        ))
        .layer(CompressionLayer::new())
        .layer(TraceLayer::new_for_http());

    tracing::info!("Listening on http://{addr}");
    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .expect("Failed to bind listener");
    axum::serve(listener, router.into_make_service())
        .await
        .expect("Server error");
}

#[cfg(not(feature = "ssr"))]
fn main() {}
