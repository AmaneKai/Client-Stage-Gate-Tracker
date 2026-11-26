use icondata as i;
use leptos::prelude::*;
use leptos_icons::Icon;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Success,
    Info,
    Warning,
    Error,
    Delete,
    Loading,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToastEntry {
    pub id: u64,
    pub title: String,
    pub description: String,
    pub kind: ToastKind,
}

#[derive(Clone, Copy)]
pub struct ToastContext {
    items: RwSignal<Vec<ToastEntry>>,
    next_id: RwSignal<u64>,
}

impl ToastContext {
    pub fn provide() -> Self {
        let ctx = Self {
            items: RwSignal::new(Vec::new()),
            next_id: RwSignal::new(1),
        };
        provide_context(ctx);
        ctx
    }

    pub fn push(
        &self,
        title: impl Into<String>,
        description: impl Into<String>,
        kind: ToastKind,
    ) -> u64 {
        let id = self.next_id.get_untracked();
        self.next_id.set(id + 1);
        let entry = ToastEntry {
            id,
            title: title.into(),
            description: description.into(),
            kind,
        };
        self.items.update(|list| {
            list.push(entry);
            if list.len() > 5 {
                list.remove(0);
            }
        });

        #[cfg(target_arch = "wasm32")]
        if kind != ToastKind::Loading {
            let items = self.items;
            leptos::task::spawn_local(async move {
                gloo_timers::future::TimeoutFuture::new(4500).await;
                items.update(|list| list.retain(|t| t.id != id));
            });
        }

        id
    }

    pub fn dismiss(&self, id: u64) {
        self.items.update(|list| list.retain(|t| t.id != id));
    }

    pub fn success(&self, title: impl Into<String>, description: impl Into<String>) {
        let _ = self.push(title, description, ToastKind::Success);
    }

    pub fn info(&self, title: impl Into<String>, description: impl Into<String>) {
        let _ = self.push(title, description, ToastKind::Info);
    }

    pub fn warning(&self, title: impl Into<String>, description: impl Into<String>) {
        let _ = self.push(title, description, ToastKind::Warning);
    }

    pub fn error(&self, title: impl Into<String>, description: impl Into<String>) {
        let _ = self.push(title, description, ToastKind::Error);
    }

    pub fn delete(&self, title: impl Into<String>, description: impl Into<String>) {
        let _ = self.push(title, description, ToastKind::Delete);
    }

    pub fn loading(&self, title: impl Into<String>, description: impl Into<String>) -> u64 {
        self.push(title, description, ToastKind::Loading)
    }
}

pub fn use_toast() -> ToastContext {
    expect_context::<ToastContext>()
}

/// Bottom-right toast stack matching the exact icons and colors of legacy `src/components/ui/toast.tsx`.
#[component]
pub fn ToastViewport() -> impl IntoView {
    let ctx = use_toast();

    view! {
        <div
            class="fixed inset-x-4 bottom-4 z-[60] flex flex-col gap-2 pointer-events-none sm:right-4 sm:left-auto sm:w-full max-w-sm"
            role="region"
            aria-label="Notifications"
        >
            <For
                each=move || ctx.items.get()
                key=|t| t.id
                children=move |t| {
                    let id = t.id;
                    let (icon_bg, icon_color, icon_data, spin) = match t.kind {
                        ToastKind::Success => ("bg-emerald-100", "text-emerald-600", i::LuCircleCheck, false),
                        ToastKind::Info => ("bg-blue-100", "text-brand-600", i::LuInfo, false),
                        ToastKind::Warning => ("bg-amber-100", "text-amber-600", i::LuTriangleAlert, false),
                        ToastKind::Error => ("bg-red-100", "text-destructive", i::LuOctagonX, false),
                        ToastKind::Delete => ("bg-emerald-100", "text-emerald-600", i::LuOctagonX, false),
                        ToastKind::Loading => ("bg-brand-50", "text-brand-600", i::LuLoaderCircle, true),
                    };

                    view! {
                        <div class="pointer-events-auto flex items-start gap-3 rounded-lg border border-brand-100 bg-neutral-surface p-3.5 shadow-lg">
                            <div class=format!("flex h-8 w-8 shrink-0 items-center justify-center rounded-full {icon_bg} {icon_color}")>
                                <span class=if spin { "animate-spin" } else { "" }>
                                    <Icon icon=icon_data width="16" height="16" />
                                </span>
                            </div>
                            <div class="min-w-0 flex-1">
                                <p class="text-sm font-semibold text-foreground">{t.title}</p>
                                {(!t.description.is_empty()).then(|| view! {
                                    <p class="mt-0.5 text-xs text-muted-foreground break-words">{t.description}</p>
                                })}
                            </div>
                            <button
                                type="button"
                                aria-label="Close toast"
                                class="rounded p-1 text-muted-foreground hover:bg-muted hover:text-foreground cursor-pointer"
                                on:click=move |_| ctx.dismiss(id)
                            >
                                <Icon icon=i::LuX width="14" height="14" />
                            </button>
                        </div>
                    }
                }
            />
        </div>
    }
}
