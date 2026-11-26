use crate::api::{get_current_profile_fn, logout_fn};
use domain::ProfileDto;
use leptos::prelude::*;
use leptos_router::hooks::{use_location, use_navigate};

#[derive(Clone, Copy)]
pub struct AuthContext {
    pub profile: RwSignal<Option<ProfileDto>>,
    pub loaded: RwSignal<bool>,
    pub refresh: Callback<()>,
    pub logout: Callback<()>,
}

const AUTH_PAGES: [&str; 4] = ["/login", "/signup/staff", "/signup/client", "/"];

#[component]
pub fn AuthProvider(children: Children) -> impl IntoView {
    let profile = RwSignal::new(None::<ProfileDto>);
    let loaded = RwSignal::new(false);
    let reload_trigger = RwSignal::new(0u32);

    let resource = Resource::new(
        move || reload_trigger.get(),
        |_| async move { get_current_profile_fn().await.ok().flatten() },
    );

    Effect::new(move |_| {
        if let Some(val) = resource.get() {
            profile.set(val);
            loaded.set(true);
        }
    });

    let location = use_location();
    let navigate = use_navigate();
    let nav_redirect = navigate.clone();

    Effect::new(move |_| {
        if !loaded.get() {
            return;
        }
        let path = location.pathname.get();
        let has_user = profile.get().is_some();
        let is_public = path.starts_with("/login") || path.starts_with("/signup") || path == "/";

        if !has_user && !is_public {
            nav_redirect("/login", Default::default());
        } else if has_user && AUTH_PAGES.contains(&path.as_str()) {
            let is_client = profile.get().as_ref().is_some_and(|p| p.is_client());
            if path == "/" {
                let target = if is_client { "/dashboard" } else { "/projects" };
                nav_redirect(target, Default::default());
            } else {
                nav_redirect("/dashboard", Default::default());
            }
        }
    });

    let logging_out = RwSignal::new(false);
    let nav_logout = navigate.clone();
    let logout = Callback::new(move |()| {
        if logging_out.get_untracked() {
            return;
        }
        logging_out.set(true);
        let nav = nav_logout.clone();
        leptos::task::spawn_local(async move {
            let _ = logout_fn().await;
            profile.set(None);
            logging_out.set(false);
            nav("/login", Default::default());
        });
    });

    let refresh = Callback::new(move |()| {
        reload_trigger.update(|n| *n += 1);
    });

    provide_context(AuthContext {
        profile,
        loaded,
        refresh,
        logout,
    });

    children()
}

pub fn use_auth() -> AuthContext {
    expect_context::<AuthContext>()
}
