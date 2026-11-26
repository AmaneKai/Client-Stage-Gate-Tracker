use leptos::prelude::*;
use leptos_ui::clx;

// Adapted from rust-ui/leptos-ui `ui/table.rs`
mod components {
    use super::*;

    clx! {TableWrapper, div, "overflow-x-auto rounded-lg border border-brand-100 bg-neutral-surface"}
    clx! {Table, table, "w-full text-left text-sm"}
    clx! {TableHeader, thead, "bg-muted/40 text-[11px] font-semibold uppercase tracking-wider text-muted-foreground border-b border-border"}
    clx! {TableRow, tr, "border-t border-border transition-colors hover:bg-brand-10/60"}
    clx! {TableHead, th, "px-4 py-2.5 font-semibold align-middle select-none"}
    clx! {TableBody, tbody, "[&_tr:first-child]:border-t-0"}
    clx! {TableCell, td, "px-4 py-3 align-middle"}
}

pub use components::*;
