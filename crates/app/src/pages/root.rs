use crate::shell::use_auth;
use leptos::prelude::*;
use leptos_router::hooks::use_navigate;

/// `/` — Role-aware redirect: anonymous -> /login, client -> /dashboard, staff -> /projects.
#[component]
pub fn RootRedirectPage() -> impl IntoView {
    let auth = use_auth();
    let navigate = use_navigate();

    Effect::new(move |_| {
        if !auth.loaded.get() {
            return;
        }
        match auth.profile.get() {
            None => navigate("/login", Default::default()),
            Some(p) if p.is_client() => navigate("/dashboard", Default::default()),
            Some(_) => navigate("/projects", Default::default()),
        }
    });

    view! {
        <div class="flex min-h-screen items-center justify-center bg-background text-sm text-muted-foreground">
            "Redirecting…"
        </div>
    }
}
