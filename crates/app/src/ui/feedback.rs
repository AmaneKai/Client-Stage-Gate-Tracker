use leptos::prelude::*;
use leptos_ui::{clx, variants, void};
use tw_merge::tw_merge;

// Adapted from rust-ui/leptos-ui `ui/alert.rs`, `ui/empty.rs`, `ui/dialog.rs`, `ui/progress.rs`, `ui/skeleton.rs`.

variants! {
    Alert {
        base: "relative flex items-start gap-3 w-full rounded-lg border px-4 py-3 text-sm",
        variants: {
            variant: {
                Default: "border-brand-100 bg-neutral-surface text-foreground",
                Success: "border-emerald-200 bg-emerald-50 text-emerald-900",
                Warning: "border-amber-200 bg-amber-50 text-amber-900",
                Destructive: "border-destructive/30 bg-destructive/10 text-destructive",
                Info: "border-brand-200 bg-brand-10 text-brand-700",
            },
            size: {
                Default: "",
            }
        },
        component: {
            element: div
        }
    }
}

mod components {
    use super::*;

    clx! {AlertTitle, h4, "font-semibold leading-snug"}
    clx! {AlertDescription, p, "text-xs opacity-90 mt-0.5"}

    clx! {Empty, div, "flex flex-col items-center justify-center gap-2 rounded-lg border border-dashed border-border bg-neutral-surface/50 px-6 py-10 text-center"}
    clx! {EmptyTitle, h3, "text-sm font-semibold text-foreground"}
    clx! {EmptyDescription, p, "text-xs text-muted-foreground"}

    clx! {DialogHeader, div, "mb-4 flex items-start justify-between gap-3"}
    clx! {DialogTitle, h3, "text-lg font-semibold text-foreground leading-tight"}
    clx! {DialogDescription, p, "mt-1 text-xs text-muted-foreground"}
    clx! {DialogFooter, footer, "mt-6 flex items-center justify-end gap-2"}

    void! {Skeleton, div, "animate-pulse rounded-md bg-muted"}
}

pub use components::*;

#[component]
pub fn Progress(
    #[prop(into, optional)] class: String,
    #[prop(into, optional)] indicator_class: String,
    #[prop(into)] value: Signal<f64>,
    #[prop(default = 100.0)] max: f64,
) -> impl IntoView {
    let style = move || {
        let pct = (value.get() / max * 100.0).clamp(0.0, 100.0);
        format!("width: {pct:.1}%;")
    };
    let track = tw_merge!(
        "relative h-2 w-full overflow-hidden rounded-full bg-muted",
        class
    );
    let fill = tw_merge!(
        "h-full rounded-full bg-brand-600 transition-all duration-300",
        indicator_class
    );

    view! {
        <div
            role="progressbar"
            aria-valuemin="0"
            aria-valuemax=max.to_string()
            aria-valuenow=move || value.get().round().to_string()
            class=track
        >
            <div class=fill style=style></div>
        </div>
    }
}
