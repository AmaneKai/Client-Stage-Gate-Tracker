use leptos::prelude::*;
use leptos_ui::variants;

// Adapted from rust-ui/leptos-ui `ui/badge.rs` with Asceoft status & brand tokens.
variants! {
    Badge {
        base: "inline-flex items-center gap-1 font-semibold rounded-full border transition-colors w-fit whitespace-nowrap",
        variants: {
            variant: {
                Default: "border-transparent bg-brand-600 text-neutral-surface",
                Brand: "border-transparent bg-brand-50 text-brand-600",
                Secondary: "border-transparent bg-secondary text-secondary-foreground",
                Muted: "border-transparent bg-muted text-muted-foreground",
                Outline: "border-brand-100 bg-neutral-surface text-foreground",
                Success: "border-emerald-200 bg-emerald-50 text-emerald-700",
                Warning: "border-amber-200 bg-amber-50 text-amber-800",
                Destructive: "border-red-200 bg-red-50 text-red-700",
                Info: "border-sky-200 bg-sky-50 text-sky-700",
            },
            size: {
                Default: "px-2.5 py-0.5 text-xs",
                Sm: "px-2 py-0.5 text-[10px]",
                Lg: "px-3 py-1 text-sm",
            }
        },
        component: {
            element: span
        }
    }
}
