use leptos::prelude::*;
use leptos_ui::clx;

// Adapted from rust-ui/leptos-ui `ui/card.rs` with Asceoft surface & border tokens.
mod components {
    use super::*;

    clx! {Card, div, "rounded-lg border border-brand-100 bg-neutral-surface"}
    clx! {CardHeader, div, "flex items-center justify-between gap-3 px-5 py-4 border-b border-border"}
    clx! {CardTitle, h3, "text-base font-semibold text-foreground leading-none"}
    clx! {CardDescription, p, "text-xs text-muted-foreground"}
    clx! {CardContent, div, "p-5"}
    clx! {CardFooter, footer, "flex items-center justify-end gap-2 px-5 py-3.5 border-t border-border bg-muted/40"}
    clx! {CardAction, div, "flex items-center gap-2 shrink-0"}
    clx! {SurfaceCard, div, "rounded-lg border border-brand-100 bg-neutral-surface"}

    // Consistent page heading composition across all 14 routes
    clx! {PageHeader, div, "flex flex-wrap items-start justify-between gap-4"}
    clx! {PageTitle, h1, "text-4xl font-light tracking-tight text-foreground"}
    clx! {PageSubtitle, p, "mt-1.5 text-sm text-muted-foreground"}
}

pub use components::*;
