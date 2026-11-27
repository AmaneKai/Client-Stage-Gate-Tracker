use crate::shell::use_auth;
use crate::ui::{
    Badge, BadgeVariant, Button, ButtonSize, ButtonVariant, Card, Divider, truncate_label,
};
use domain::get_initials;
use icondata as i;
use leptos::prelude::*;
use leptos_icons::Icon;
use leptos_router::components::A;
use leptos_router::hooks::use_location;
use leptos_use_on_click_outside::on_click_outside;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BreadcrumbItem {
    pub label: String,
    pub href: Option<String>,
}

#[derive(Clone, Copy)]
pub struct BreadcrumbContext {
    pub override_items: RwSignal<Option<Vec<BreadcrumbItem>>>,
}

impl BreadcrumbContext {
    pub fn provide() -> Self {
        let ctx = Self {
            override_items: RwSignal::new(None),
        };
        provide_context(ctx);
        ctx
    }

    pub fn set(&self, items: Vec<BreadcrumbItem>) {
        self.override_items.set(Some(items));
    }

    pub fn clear(&self) {
        self.override_items.set(None);
    }
}

pub fn use_breadcrumbs() -> BreadcrumbContext {
    expect_context::<BreadcrumbContext>()
}

fn section_label(seg: &str) -> String {
    match seg {
        "gates" => "Gates".to_string(),
        "gate" => "Gate".to_string(),
        "phases" => "Phases".to_string(),
        "modules" => "Modules".to_string(),
        "stages" => "Stages".to_string(),
        "workflows" => "Workflows".to_string(),
        "contract" => "Contract".to_string(),
        "contracts" => "Contracts".to_string(),
        "analytics" => "Analytics".to_string(),
        "credentials" => "Credentials".to_string(),
        "variables" => "Project Variables".to_string(),
        "dashboard-analytics" => "Dashboard Analytics".to_string(),
        "issues" => "Issues".to_string(),
        "team" => "Project Team".to_string(),
        "clients" => "Clients".to_string(),
        "dashboard" => "Dashboard".to_string(),
        "projects" => "Projects".to_string(),
        other => {
            let mut chars = other.chars();
            match chars.next() {
                None => String::new(),
                Some(f) => f.to_uppercase().collect::<String>() + chars.as_str(),
            }
        }
    }
}

/// Authenticated App Shell: Sidebar (w-52 / w-16) + TopNav (Breadcrumbs + AccountMenu) + `max-w-[75vw]` wrapper.
#[component]
pub fn AppShell(children: Children) -> impl IntoView {
    let auth = use_auth();
    let location = use_location();
    let collapsed = RwSignal::new(false);
    let breadcrumbs_ctx = use_breadcrumbs();

    let last_path = RwSignal::new(location.pathname.get_untracked());
    Effect::new(move |_| {
        let current = location.pathname.get();
        if current != last_path.get_untracked() {
            last_path.set(current);
            breadcrumbs_ctx.clear();
        }
    });

    let show_clients_link = move || auth.profile.get().is_some_and(|p| !p.is_client());

    let nav_item = move |label: &'static str, href: &'static str, icon_data: icondata::Icon| {
        let active = move || location.pathname.get().starts_with(href);
        view! {
            <A
                href=href
                attr:class=move || format!(
                    "flex items-center gap-3 rounded-md px-3 py-2 text-sm transition-colors {}",
                    if active() {
                        "bg-gray-100 text-gray-900 font-medium"
                    } else {
                        "text-gray-500 hover:bg-gray-50 hover:text-gray-700"
                    }
                )
            >
                <span class="shrink-0">
                    <Icon icon=icon_data width="18" height="18" />
                </span>
                <Show when=move || !collapsed.get()>
                    <span class="truncate">{label}</span>
                </Show>
            </A>
        }
    };

    view! {
        <div class="flex h-screen w-full overflow-hidden bg-background">
            <aside class=move || format!(
                "flex flex-col h-full bg-neutral-surface border-r border-gray-200 transition-all duration-300 ease-in-out overflow-hidden shrink-0 {}",
                if collapsed.get() { "w-16" } else { "w-52" }
            )>
                <div class="flex items-center justify-between px-4 py-5 border-b border-gray-100">
                    <A href="/dashboard" attr:class="flex flex-col items-start">
                        <Show
                            when=move || !collapsed.get()
                            fallback=|| view! {
                                <img
                                    src="/assets/logo/asceoft-icon-black.svg"
                                    alt="Asceoft"
                                    width="18"
                                    height="18"
                                    class="mx-auto"
                                />
                            }
                        >
                            <img
                                src="/assets/logo/asceoft-logo-black.svg"
                                alt="Asceoft"
                                width="91"
                                height="18"
                            />
                            <span class="font-mono text-[9px] font-semibold tracking-[0.18em] text-gray-400 uppercase mt-1">
                                "Studio Portal"
                            </span>
                        </Show>
                    </A>
                </div>

                <nav class="flex-1 flex flex-col gap-1 p-3">
                    {nav_item("Dashboard", "/dashboard", i::LuLayoutDashboard)}
                    {nav_item("Projects", "/projects", i::LuFolder)}
                    <Show when=show_clients_link>
                        {nav_item("Clients", "/clients", i::LuContactRound)}
                    </Show>
                    {nav_item("Acesoft Team", "/team", i::LuUsers)}
                </nav>

                <div class="border-t border-gray-100 p-3">
                    <Button
                        variant=ButtonVariant::Ghost
                        size=ButtonSize::Full
                        class="justify-start gap-3 px-3 font-normal text-gray-500 hover:bg-gray-50 hover:text-gray-700"
                        attr:r#type="button"
                        attr:title=move || if collapsed.get() { "Expand sidebar" } else { "Collapse sidebar" }
                        on:click=move |_| collapsed.update(|c| *c = !*c)
                    >
                        {move || if collapsed.get() {
                            view! { <Icon icon=i::LuPanelLeftOpen width="18" height="18" /> }.into_any()
                        } else {
                            view! { <Icon icon=i::LuPanelLeftClose width="18" height="18" /> }.into_any()
                        }}
                        <Show when=move || !collapsed.get()>
                            <span>"Collapse"</span>
                        </Show>
                    </Button>
                </div>
            </aside>

            <div class="flex flex-1 flex-col min-w-0 overflow-hidden">
                <TopNav />
                <main class="flex-1 overflow-y-auto">
                    <div class="min-h-[80vh] w-full max-w-7xl mx-auto px-4 sm:px-6 lg:px-8 py-8">
                        {children()}
                    </div>
                </main>
            </div>
        </div>
    }
}

#[component]
fn TopNav() -> impl IntoView {
    let location = use_location();
    let bc_ctx = use_breadcrumbs();

    let items = Memo::new(move |_| {
        if let Some(custom) = bc_ctx.override_items.get() {
            return custom;
        }
        let path = location.pathname.get();
        let segs: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
        let mut acc = String::new();
        let len = segs.len();
        segs.into_iter()
            .enumerate()
            .map(|(idx, seg)| {
                acc.push('/');
                acc.push_str(seg);
                let label = if seg.len() == 36 && seg.chars().filter(|&c| c == '-').count() == 4 {
                    if idx == 1 {
                        "Project".to_string()
                    } else {
                        "Detail".to_string()
                    }
                } else {
                    section_label(seg)
                };
                BreadcrumbItem {
                    label,
                    href: if idx + 1 == len {
                        None
                    } else {
                        Some(acc.clone())
                    },
                }
            })
            .collect::<Vec<_>>()
    });

    view! {
        <header class="bg-neutral-surface relative flex items-center justify-between px-8 py-3 border-b border-brand-100 shrink-0">
            <nav aria-label="Breadcrumb" class="flex items-center gap-1.5 text-sm overflow-x-auto hide-scrollbar">
                {move || {
                    let list = items.get();
                    let last_idx = list.len().saturating_sub(1);
                    list.into_iter().enumerate().map(|(idx, item)| {
                        let is_last = idx == last_idx;
                        let truncated = truncate_label(&item.label, 20);
                        let full = item.label.clone();
                        view! {
                            <div class="flex items-center gap-1.5 shrink-0">
                                {(idx > 0).then(|| view! {
                                    <span class="text-muted-foreground">
                                        <Icon icon=i::LuChevronRight width="12" height="12" />
                                    </span>
                                })}
                                {match (is_last, item.href) {
                                    (false, Some(href)) => view! {
                                        <A
                                            href=href
                                            attr:title=full
                                            attr:class="text-gray-700 hover:text-brand-500 transition-colors"
                                        >
                                            {truncated}
                                        </A>
                                    }.into_any(),
                                    _ => view! {
                                        <span
                                            title=full
                                            class=if is_last { "text-brand-500 font-medium" } else { "text-gray-700" }
                                        >
                                            {truncated}
                                        </span>
                                    }.into_any(),
                                }}
                            </div>
                        }
                    }).collect_view()
                }}
            </nav>

            <div class="flex items-center gap-4 shrink-0">
                <div class="w-px h-5 bg-gray-200"></div>
                <AccountMenu />
            </div>
        </header>
    }
}

#[component]
fn AccountMenu() -> impl IntoView {
    let auth = use_auth();
    let open = RwSignal::new(false);
    let logging_out = RwSignal::new(false);
    let menu_ref = NodeRef::<leptos::html::Div>::new();

    let _ = on_click_outside(menu_ref, move |_| {
        open.set(false);
    });

    let initials = move || {
        auth.profile
            .get()
            .map(|p| get_initials(&p.full_name()))
            .unwrap_or_else(|| "?".to_string())
    };

    view! {
        <div class="relative" node_ref=menu_ref>
            <Button
                size=ButtonSize::IconSm
                class="rounded-full overflow-hidden text-xs font-bold ring-2 ring-transparent hover:ring-indigo-200 shadow-none"
                attr:r#type="button"
                attr:aria-label="Account menu"
                attr:aria-expanded=move || open.get().to_string()
                on:click=move |_| open.update(|v| *v = !*v)
            >
                {initials}
            </Button>

            <Show when=move || open.get()>
                <Card class="absolute right-0 mt-2 w-72 bg-popover p-5 shadow-xl z-50">
                    {move || {
                        let p = auth.profile.get();
                        let full_name = p
                            .as_ref()
                            .map(|u| {
                                let n = u.full_name();
                                if n.is_empty() { "User".to_string() } else { n }
                            })
                            .unwrap_or_else(|| "User".to_string());
                        let badge_label = match &p {
                            Some(u) if u.is_client() => u.client_name.clone().unwrap_or_else(|| "Client".to_string()),
                            Some(u) => u.department_name.clone().unwrap_or_else(|| "No Department".to_string()),
                            None => "No Department".to_string(),
                        };
                        let job = p.as_ref().and_then(|u| u.job_title.clone());
                        let email = p.as_ref().map(|u| u.email.clone()).unwrap_or_default();
                        let phone = p.as_ref().and_then(|u| u.phone.clone());

                        view! {
                            <div class="flex flex-col items-center text-center">
                                <div class="flex h-16 w-16 items-center justify-center rounded-full bg-brand-600 text-lg font-bold text-neutral-surface">
                                    {get_initials(&full_name)}
                                </div>
                                <p class="mt-3 text-base font-semibold text-foreground">{full_name}</p>
                                <Badge variant=BadgeVariant::Secondary class="mt-1.5 text-[11px] font-medium tracking-wide uppercase">
                                    {badge_label}
                                </Badge>
                                {job.filter(|j| !j.is_empty()).map(|j| view! {
                                    <p class="mt-2 text-xs text-muted-foreground">{j}</p>
                                })}
                                <Divider class="my-3" />
                                <div class="w-full space-y-1 text-xs text-muted-foreground">
                                    <p class="truncate">{email}</p>
                                    {phone.filter(|ph| !ph.is_empty()).map(|ph| view! {
                                        <p>{ph}</p>
                                    })}
                                </div>
                                <Button
                                    size=ButtonSize::Full
                                    class="mt-4 tracking-wide"
                                    attr:r#type="button"
                                    attr:disabled=move || logging_out.get()
                                    on:click=move |_| {
                                        logging_out.set(true);
                                        open.set(false);
                                        auth.logout.run(());
                                    }
                                >
                                    {move || if logging_out.get() { "LOG OUT…" } else { "LOG OUT" }}
                                </Button>
                            </div>
                        }
                    }}
                </Card>
            </Show>
        </div>
    }
}
