use leptos::prelude::*;
use leptos_ui::variants;

// Adapted from rust-ui/leptos-ui `ui/button.rs` with Asceoft @theme tokens.
variants! {
    Button {
        base: "inline-flex items-center justify-center gap-2 whitespace-nowrap rounded-md text-sm font-medium transition-all disabled:pointer-events-none disabled:opacity-50 [&_svg]:pointer-events-none shrink-0 [&_svg]:shrink-0 outline-none focus-visible:ring-2 focus-visible:ring-ring w-fit cursor-pointer active:scale-[0.98] select-none",
        variants: {
            variant: {
                Default: "bg-brand-600 text-neutral-surface shadow-xs hover:bg-brand-500",
                Destructive: "bg-destructive text-destructive-foreground shadow-xs hover:bg-destructive/90",
                Outline: "border border-input bg-neutral-surface text-foreground shadow-xs hover:bg-muted",
                Secondary: "border border-brand-100 bg-secondary text-secondary-foreground hover:bg-brand-100/60",
                Ghost: "text-foreground hover:bg-muted",
                Success: "bg-emerald-600 text-white shadow-xs hover:bg-emerald-700",
                DestructiveOutline: "border border-destructive/30 bg-neutral-surface text-destructive hover:bg-destructive/10",
                Link: "text-brand-600 underline-offset-4 hover:underline",
            },
            size: {
                Default: "h-9 px-4 py-2",
                Sm: "h-8 rounded-md gap-1.5 px-3 text-xs",
                Lg: "h-10 rounded-md px-6",
                Full: "h-9 w-full px-4 py-2",
                Icon: "size-9",
                IconSm: "size-8 rounded-md",
                IconXs: "size-6 rounded-md",
            }
        },
        component: {
            element: button,
            support_href: true,
            support_aria_current: true
        }
    }
}
