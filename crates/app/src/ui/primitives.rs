use crate::ui::{
    Button, ButtonVariant, DialogDescription, DialogFooter, DialogTitle, FieldError,
    INPUT_BASE_CLASS, INPUT_ERROR_CLASS, Input,
};
use biji_ui::components::separator as biji_separator;
use domain::{COUNTRY_CODES, TAG_COLORS, get_pastel_style, parse_phone_number};
use icondata as i;
use leptos::prelude::*;
use leptos_icons::Icon;
use leptos_router::components::A;
use tw_merge::tw_merge;

/// Tailwind class-merge utility backed by `tw_merge`.
pub fn cn(a: &str, b: &str) -> String {
    tw_merge!(a, b)
}

#[component]
pub fn Divider(#[prop(optional, into)] class: String) -> impl IntoView {
    view! {
        <biji_separator::Root class=cn("h-px w-full bg-border", &class) />
    }
}

#[component]
pub fn BackLink(#[prop(into)] href: String) -> impl IntoView {
    view! {
        <A
            href=href
            attr:class="inline-flex items-center gap-1.5 text-sm font-medium text-muted-foreground hover:text-foreground transition-colors mb-3"
        >
            <Icon icon=i::LuArrowLeft width="15" height="15" />
            <span>"Back"</span>
        </A>
    }
}

#[component]
pub fn SearchingStatus() -> impl IntoView {
    view! {
        <div role="status" class="flex min-h-60 items-center justify-center gap-2 text-base text-neutral-border">
            <span class="animate-spin inline-flex">
                <Icon icon=i::LuLoaderCircle width="18" height="18" />
            </span>
            <span>"Searching..."</span>
        </div>
    }
}

#[component]
pub fn LackingStatus() -> impl IntoView {
    view! {
        <div class="flex min-h-60 items-center justify-center text-base text-neutral-border">
            "No results found."
        </div>
    }
}

#[component]
pub fn TagBadge(
    #[prop(into)] name: String,
    color: Option<String>,
    #[prop(optional)] removable: bool,
    #[prop(optional)] on_remove: Option<Callback<()>>,
) -> impl IntoView {
    let style = get_pastel_style(color.as_deref().or(Some("#06B6D4")));
    let inline = format!(
        "background-color: {}; color: {}; border-color: {};",
        style.bg, style.text, style.border
    );

    view! {
        <span
            class=cn(
                "inline-flex items-center gap-1 rounded-full border px-2.5 py-0.5 text-xs font-medium",
                if removable { "cursor-pointer hover:opacity-80" } else { "" }
            )
            style=inline
            on:click=move |_| {
                if let Some(cb) = on_remove {
                    cb.run(());
                }
            }
        >
            <span>{name}</span>
            {removable.then(|| view! { <Icon icon=i::LuX width="11" height="11" /> })}
        </span>
    }
}

/// 18-color Tag ColorPicker matching `src/shared/ui/tag-primitives.tsx`.
#[component]
pub fn ColorPicker(selected: RwSignal<String>) -> impl IntoView {
    view! {
        <div class="grid grid-cols-9 gap-1.5 w-full mt-2">
            {TAG_COLORS.into_iter().map(|hex| {
                let hex_str = hex.to_string();
                let is_sel = move || selected.get().eq_ignore_ascii_case(hex);
                let style = move || {
                    if is_sel() {
                        format!(
                            "background-color: {hex}; box-shadow: 0 0 0 2px var(--color-neutral-surface), 0 0 0 4px {hex};"
                        )
                    } else {
                        format!("background-color: {hex};")
                    }
                };
                view! {
                    <button
                        type="button"
                        aria-label=format!("Select color {hex}")
                        class="flex h-7 w-7 items-center justify-center rounded-md transition-transform hover:scale-105 cursor-pointer"
                        style=style
                        on:click=move |_| selected.set(hex_str.clone())
                    >
                        <Show when=is_sel>
                            <span class="text-white">
                                <Icon icon=i::LuCheck width="14" height="14" />
                            </span>
                        </Show>
                    </button>
                }
            }).collect_view()}
        </div>
    }
}

#[component]
pub fn PasswordInput(
    value: RwSignal<String>,
    #[prop(into)] id: String,
    #[prop(into)] placeholder: String,
    #[prop(optional, into)] autocomplete: Option<String>,
    #[prop(optional)] has_error: Signal<bool>,
) -> impl IntoView {
    let visible = RwSignal::new(false);

    view! {
        <div class="relative">
            <input
                id=id
                type=move || if visible.get() { "text" } else { "password" }
                autocomplete=autocomplete.unwrap_or_else(|| "current-password".to_string())
                placeholder=placeholder
                prop:value=move || value.get()
                on:input=move |ev| value.set(event_target_value(&ev))
                class=move || {
                    let err = if has_error.get() { INPUT_ERROR_CLASS } else { "" };
                    tw_merge!(INPUT_BASE_CLASS, "pr-11", err)
                }
            />
            <button
                type="button"
                aria-label=move || if visible.get() { "Hide password" } else { "Show password" }
                class="absolute right-2.5 top-1/2 -translate-y-1/2 text-muted-foreground hover:text-foreground cursor-pointer p-1"
                on:click=move |_| visible.update(|v| *v = !*v)
            >
                {move || if visible.get() {
                    view! { <Icon icon=i::LuEyeOff width="16" height="16" /> }.into_any()
                } else {
                    view! { <Icon icon=i::LuEye width="16" height="16" /> }.into_any()
                }}
            </button>
        </div>
    }
}

/// Phone input with country-code selector matching `src/components/ui/phone-input.tsx`.
#[component]
pub fn PhoneInput(
    value: RwSignal<String>,
    #[prop(into)] id: String,
    #[prop(optional, into)] placeholder: Option<String>,
    #[prop(optional)] has_error: Signal<bool>,
) -> impl IntoView {
    let (init_code, init_local) = parse_phone_number(&value.get_untracked());
    let selected_code = RwSignal::new(init_code.to_string());
    let local_part = RwSignal::new(init_local);
    let last_emitted = RwSignal::new(value.get_untracked());

    Effect::new(move |_| {
        let raw = value.get();
        if raw != last_emitted.get_untracked() {
            let (code, local) = parse_phone_number(&raw);
            selected_code.set(code.to_string());
            local_part.set(local);
            last_emitted.set(raw);
        }
    });

    let sync_value = move |code: String, num: String| {
        let trimmed = num.trim();
        let next = if trimmed.is_empty() {
            String::new()
        } else if trimmed.starts_with('+') {
            trimmed.to_string()
        } else {
            format!("{code} {trimmed}")
        };
        last_emitted.set(next.clone());
        value.set(next);
    };

    view! {
        <div class=move || cn(
            "flex items-center rounded-md border border-input bg-neutral-surface focus-within:ring-2 focus-within:ring-ring",
            if has_error.get() { INPUT_ERROR_CLASS } else { "" }
        )>
            <select
                aria-label="Country code"
                class="h-9 rounded-l-md border-r border-input bg-muted/40 px-2 text-xs font-medium text-foreground focus:outline-none"
                prop:value=move || selected_code.get()
                on:change=move |ev| {
                    let c = event_target_value(&ev);
                    selected_code.set(c.clone());
                    sync_value(c, local_part.get_untracked());
                }
            >
                {COUNTRY_CODES.into_iter().map(|(iso, name, dial)| {
                    view! { <option value=dial>{format!("{iso} {dial} ({name})")}</option> }
                }).collect_view()}
            </select>
            <input
                id=id
                type="tel"
                placeholder=placeholder.unwrap_or_else(|| "+1 (555) 000-0000".to_string())
                class="w-full rounded-r-md bg-transparent px-3 py-2 text-sm text-foreground placeholder:text-muted-foreground focus:outline-none"
                prop:value=move || local_part.get()
                on:input=move |ev| {
                    let v = event_target_value(&ev);
                    local_part.set(v.clone());
                    sync_value(selected_code.get_untracked(), v);
                }
            />
        </div>
    }
}

/// Accessible modal shell with backdrop and Escape-key dismissal.
#[component]
pub fn Modal(
    open: Signal<bool>,
    on_close: Callback<()>,
    #[prop(optional, into)] max_width: Option<String>,
    children: ChildrenFn,
) -> impl IntoView {
    let mw = max_width.unwrap_or_else(|| "max-w-lg".to_string());
    let children = StoredValue::new(children);

    let esc_handle = window_event_listener(leptos::ev::keydown, move |ev| {
        if ev.key() == "Escape" && open.get_untracked() {
            on_close.run(());
        }
    });
    on_cleanup(move || esc_handle.remove());

    view! {
        <Show when=move || open.get()>
            <div
                class="fixed inset-0 z-50 flex items-center justify-center bg-foreground/40 backdrop-blur-[1px] p-4"
                role="dialog"
                aria-modal="true"
                on:click=move |_| on_close.run(())
            >
                <div
                    class=format!(
                        "relative w-full {mw} max-h-[90vh] overflow-y-auto rounded-lg border border-brand-100 bg-neutral-surface p-6 shadow-xl"
                    )
                    on:click=move |ev| ev.stop_propagation()
                >
                    {children.with_value(|c| c())}
                </div>
            </div>
        </Show>
    }
}

/// Reusable confirmation modal composed with rust-ui `<Modal>`, `<DialogTitle>`, `<Button>`.
#[component]
pub fn ConfirmationModal(
    open: Signal<bool>,
    #[prop(into)] title: Signal<String>,
    #[prop(into)] description: Signal<String>,
    #[prop(into)] confirm_label: Signal<String>,
    #[prop(optional, into)] cancel_label: Option<String>,
    #[prop(optional)] destructive: bool,
    #[prop(optional)] busy: Signal<bool>,
    on_cancel: Callback<()>,
    on_confirm: Callback<()>,
) -> impl IntoView {
    let cancel_text = StoredValue::new(cancel_label.unwrap_or_else(|| "Cancel".to_string()));
    let confirm_variant = if destructive {
        ButtonVariant::Destructive
    } else {
        ButtonVariant::Default
    };

    view! {
        <Modal open=open on_close=on_cancel max_width="max-w-md">
            <DialogTitle>{move || title.get()}</DialogTitle>
            <DialogDescription class="mt-2 text-sm">{move || description.get()}</DialogDescription>
            <DialogFooter>
                <Button
                    variant=ButtonVariant::Outline
                    attr:r#type="button"
                    on:click=move |_| on_cancel.run(())
                >
                    {move || cancel_text.get_value()}
                </Button>
                <Button
                    variant=confirm_variant
                    attr:r#type="button"
                    attr:disabled=move || busy.get()
                    on:click=move |_| on_confirm.run(())
                >
                    {move || confirm_label.get()}
                </Button>
            </DialogFooter>
        </Modal>
    }
}

/// Type-exact-phrase confirmation modal composed with rust-ui `<Modal>`, `<Input>`, `<Button>`.
#[component]
pub fn ConfirmPhraseModal(
    open: Signal<bool>,
    #[prop(into)] title: Signal<String>,
    #[prop(into)] description: Signal<String>,
    #[prop(into)] phrase: Signal<String>,
    #[prop(into)] placeholder: Signal<String>,
    #[prop(into)] confirm_label: Signal<String>,
    #[prop(optional)] destructive: bool,
    #[prop(optional)] busy: Signal<bool>,
    on_cancel: Callback<()>,
    on_confirm: Callback<()>,
) -> impl IntoView {
    let typed = RwSignal::new(String::new());
    let mismatch = RwSignal::new(false);

    Effect::new(move |_| {
        if open.get() {
            typed.set(String::new());
            mismatch.set(false);
        }
    });

    let matches_phrase =
        move || typed.get().trim() == phrase.get().trim() && !phrase.get().trim().is_empty();
    let confirm_variant = if destructive {
        ButtonVariant::Destructive
    } else {
        ButtonVariant::Default
    };

    view! {
        <Modal open=open on_close=on_cancel max_width="max-w-md">
            <div class="-mx-6 -mt-6 mb-4 border-b border-lavender-300 bg-muted px-6 py-4 rounded-t-lg">
                <DialogTitle class="text-base">{move || title.get()}</DialogTitle>
            </div>
            <p class="text-sm text-muted-foreground leading-relaxed">{move || description.get()}</p>
            <div class="mt-4">
                <Input
                    value=typed
                    placeholder=placeholder.get_untracked()
                    has_error=Signal::derive(move || mismatch.get())
                    on_input_cb=Callback::new(move |_| mismatch.set(false))
                />
                <Show when=move || mismatch.get()>
                    <FieldError>"The entered text does not match."</FieldError>
                </Show>
            </div>
            <div class="-mx-6 -mb-6 mt-6 flex justify-end gap-2 border-t border-lavender-300 bg-muted px-6 py-3.5 rounded-b-lg">
                <Button
                    variant=ButtonVariant::Outline
                    attr:r#type="button"
                    on:click=move |_| on_cancel.run(())
                >
                    "Cancel"
                </Button>
                <Button
                    variant=confirm_variant
                    attr:r#type="button"
                    attr:disabled=move || busy.get() || !matches_phrase()
                    on:click=move |_| {
                        if matches_phrase() {
                            on_confirm.run(());
                        } else {
                            mismatch.set(true);
                        }
                    }
                >
                    {move || confirm_label.get()}
                </Button>
            </div>
        </Modal>
    }
}

/// Full-screen image lightbox matching `src/shared/ui/image-lightbox.tsx`.
#[component]
pub fn ImageLightbox(src: RwSignal<Option<String>>) -> impl IntoView {
    let esc_handle = window_event_listener(leptos::ev::keydown, move |ev| {
        if ev.key() == "Escape" && src.get_untracked().is_some() {
            src.set(None);
        }
    });
    on_cleanup(move || esc_handle.remove());

    view! {
        <Show when=move || src.get().is_some()>
            <div
                class="fixed inset-0 z-[60] flex items-center justify-center bg-foreground/70 p-4"
                on:click=move |_| src.set(None)
            >
                <button
                    type="button"
                    aria-label="Close"
                    class="absolute right-5 top-5 rounded-full bg-neutral-surface/90 p-2 text-foreground hover:bg-neutral-surface cursor-pointer shadow"
                    on:click=move |_| src.set(None)
                >
                    <Icon icon=i::LuX width="20" height="20" />
                </button>
                <img
                    src=move || src.get().unwrap_or_default()
                    alt="Attachment preview"
                    class="max-h-[90vh] max-w-[90vw] w-auto h-auto rounded-md object-contain shadow-2xl"
                    on:click=move |ev| ev.stop_propagation()
                />
            </div>
        </Show>
    }
}
