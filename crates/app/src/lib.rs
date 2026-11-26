#![recursion_limit = "512"]

pub mod api;
pub mod pages;
pub mod shell;
pub mod ui;

use leptos::prelude::*;
use leptos_fetch::QueryClient;
use leptos_meta::{Link, Meta, MetaTags, Stylesheet, Title, provide_meta_context};
use leptos_router::components::{Route, Router, Routes};
use leptos_router::path;

use pages::{
    analytics::DashboardAnalyticsPage,
    auth::{ClientSignupPage, LoginPage, StaffSignupPage},
    clients::ClientsPage,
    contract::ContractPage,
    dashboard::DashboardPage,
    gate_overview::GateOverviewPage,
    issues::IssuesPage,
    project_structure::ProjectStructurePage,
    projects::ProjectsPage,
    root::RootRedirectPage,
    stage_editor::StageEditorPage,
    team::TeamPage,
    ticket_board::TicketBoardPage,
    variables::VariablesPage,
};
use shell::AuthProvider;
use ui::{ToastContext, ToastViewport};

pub fn shell(options: LeptosOptions) -> impl IntoView {
    view! {
        <!DOCTYPE html>
        <html lang="en">
            <head>
                <meta charset="utf-8" />
                <meta name="viewport" content="width=device-width, initial-scale=1" />
                <link rel="icon" type="image/svg+xml" href="/assets/logo/asceoft-icon-black.svg" />
                <AutoReload options=options.clone() />
                <HydrationScripts options />
                <MetaTags />
            </head>
            <body class="min-h-full flex flex-col">
                <App />
            </body>
        </html>
    }
}

#[component]
pub fn App() -> impl IntoView {
    provide_meta_context();
    QueryClient::new().provide();
    ToastContext::provide();
    shell::BreadcrumbContext::provide();

    view! {
        <Title text="Client Stage Gate Tracker" />
        <Meta name="description" content="Acesoft project tracker" />
        <Link rel="preconnect" href="https://fonts.googleapis.com" />
        <Link rel="preconnect" href="https://fonts.gstatic.com" crossorigin="anonymous" />
        <Link
            rel="stylesheet"
            href="https://fonts.googleapis.com/css2?family=Great+Vibes&family=Hanken+Grotesk:wght@200;300;400;500;600;700&family=Inter:wght@300;400;500;600&family=JetBrains+Mono:wght@400;500;600&display=swap"
        />
        <Stylesheet id="leptos" href="/pkg/client-stage-gate-tracker.css" />

        <Router>
            <AuthProvider>
                <ToastViewport />
                <Routes fallback=|| view! {
                    <div class="flex min-h-screen flex-col items-center justify-center bg-background p-8 text-center">
                        <h2 class="text-2xl font-light text-foreground">"Page not found"</h2>
                        <p class="mt-2 text-sm text-muted-foreground">"The page you requested does not exist."</p>
                        <a href="/" class="mt-4 rounded-md bg-brand-600 px-4 py-2 text-sm font-medium text-neutral-surface hover:bg-brand-500">
                            "Return Home"
                        </a>
                    </div>
                }>
                    <Route path=path!("/") view=RootRedirectPage />
                    <Route path=path!("/login") view=LoginPage />
                    <Route path=path!("/signup/staff") view=StaffSignupPage />
                    <Route path=path!("/signup/client") view=ClientSignupPage />

                    <Route path=path!("/dashboard") view=DashboardPage />
                    <Route path=path!("/projects") view=ProjectsPage />
                    <Route path=path!("/projects/:projectId") view=ProjectStructurePage />
                    <Route path=path!("/projects/:projectId/stages/:stageId") view=StageEditorPage />
                    <Route path=path!("/projects/:projectId/stages/:stageId/gate") view=GateOverviewPage />
                    <Route path=path!("/projects/:projectId/workflows/:workflowId") view=TicketBoardPage />
                    <Route path=path!("/projects/:projectId/contract") view=ContractPage />
                    <Route path=path!("/projects/:projectId/variables") view=VariablesPage />
                    <Route path=path!("/projects/:projectId/issues") view=IssuesPage />
                    <Route path=path!("/projects/:projectId/dashboard-analytics") view=DashboardAnalyticsPage />
                    <Route path=path!("/clients") view=ClientsPage />
                    <Route path=path!("/team") view=TeamPage />
                </Routes>
            </AuthProvider>
        </Router>
    }
}

#[cfg(feature = "hydrate")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn hydrate() {
    console_error_panic_hook::set_once();
    leptos::mount::hydrate_body(App);
}
