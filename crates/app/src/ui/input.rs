use icondata as i;
use leptos::prelude::*;
use leptos_icons::Icon;
use leptos_ui::clx;
use tw_merge::tw_merge;

// Adapted from rust-ui/leptos-ui `ui/input.rs`, `ui/textarea.rs`, `ui/label.rs`, `ui/select_native.rs`, `ui/field.rs`.

pub const INPUT_BASE_CLASS: &str = "w-full rounded-md border border-input bg-neutral-surface px-3 py-2 text-sm text-foreground placeholder:text-muted-foreground transition-shadow focus:outline-none focus:ring-2 focus:ring-ring disabled:cursor-not-allowed disabled:opacity-50";
pub const INPUT_ERROR_CLASS: &str = "border-destructive ring-2 ring-destructive/20";

clx! {FieldError, p, "mt-1 text-xs text-destructive"}

#[component]
pub fn Label(
    #[prop(optional, into)] class: String,
    #[prop(optional, into)] html_for: String,
    #[prop(optional)] required: bool,
    children: Children,
) -> impl IntoView {
    let merged = tw_merge!("block text-xs font-medium text-foreground mb-1", class);
    if html_for.is_empty() {
        view! {
            <label class=merged>
                {children()}
                {required.then(|| view! { <span class="text-destructive ml-0.5">"*"</span> })}
            </label>
        }
        .into_any()
    } else {
        view! {
            <label class=merged r#for=html_for>
                {children()}
                {required.then(|| view! { <span class="text-destructive ml-0.5">"*"</span> })}
            </label>
        }
        .into_any()
    }
}

#[component]
pub fn Input(
    value: RwSignal<String>,
    #[prop(optional, into)] class: String,
    #[prop(default = "text".to_string(), into)] r#type: String,
    #[prop(optional, into)] id: Option<String>,
    #[prop(optional, into)] placeholder: Option<String>,
    #[prop(optional, into)] autocomplete: Option<String>,
    #[prop(optional)] disabled: Signal<bool>,
    #[prop(optional)] has_error: Signal<bool>,
    #[prop(optional)] on_input_cb: Option<Callback<String>>,
) -> impl IntoView {
    view! {
        <input
            id=id
            type=r#type
            autocomplete=autocomplete
            placeholder=placeholder
            disabled=move || disabled.get()
            prop:value=move || value.get()
            on:input=move |ev| {
                let v = event_target_value(&ev);
                value.set(v.clone());
                if let Some(cb) = on_input_cb {
                    cb.run(v);
                }
            }
            class=move || {
                let err = if has_error.get() { INPUT_ERROR_CLASS } else { "" };
                tw_merge!(INPUT_BASE_CLASS, err, &class)
            }
        />
    }
}

#[component]
pub fn Textarea(
    value: RwSignal<String>,
    #[prop(optional, into)] class: String,
    #[prop(optional, into)] id: Option<String>,
    #[prop(optional, into)] placeholder: Option<String>,
    #[prop(default = 3)] rows: u32,
    #[prop(optional)] disabled: Signal<bool>,
    #[prop(optional)] has_error: Signal<bool>,
    #[prop(optional)] on_input_cb: Option<Callback<String>>,
) -> impl IntoView {
    view! {
        <textarea
            id=id
            rows=rows
            placeholder=placeholder
            disabled=move || disabled.get()
            prop:value=move || value.get()
            on:input=move |ev| {
                let v = event_target_value(&ev);
                value.set(v.clone());
                if let Some(cb) = on_input_cb {
                    cb.run(v);
                }
            }
            class=move || {
                let err = if has_error.get() { INPUT_ERROR_CLASS } else { "" };
                tw_merge!(INPUT_BASE_CLASS, "min-h-16 resize-y", err, &class)
            }
        />
    }
}

#[component]
pub fn SelectNative(
    value: RwSignal<String>,
    #[prop(optional, into)] class: String,
    #[prop(optional, into)] id: Option<String>,
    #[prop(optional)] disabled: Signal<bool>,
    #[prop(optional)] has_error: Signal<bool>,
    #[prop(optional)] on_change_cb: Option<Callback<String>>,
    children: Children,
) -> impl IntoView {
    view! {
        <div class="relative">
            <select
                id=id
                disabled=move || disabled.get()
                prop:value=move || value.get()
                on:change=move |ev| {
                    let v = event_target_value(&ev);
                    value.set(v.clone());
                    if let Some(cb) = on_change_cb {
                        cb.run(v);
                    }
                }
                class=move || {
                    let err = if has_error.get() { INPUT_ERROR_CLASS } else { "" };
                    tw_merge!(INPUT_BASE_CLASS, "appearance-none pr-8 cursor-pointer", err, &class)
                }
            >
                {children()}
            </select>
            <span class="pointer-events-none absolute inset-y-0 right-2.5 flex items-center text-muted-foreground">
                <Icon icon=i::LuChevronDown width="14" height="14" />
            </span>
        </div>
    }
}

/// Reusable form field wrapper: `<Label>` + child control + reactive `<FieldError>`.
#[component]
pub fn FormField(
    #[prop(into)] label: String,
    #[prop(optional, into)] html_for: String,
    #[prop(optional)] required: bool,
    #[prop(optional)] error: Signal<Option<String>>,
    children: Children,
) -> impl IntoView {
    view! {
        <div>
            <Label html_for=html_for required=required>{label}</Label>
            {children()}
            {move || error.get().map(|msg| view! { <FieldError>{msg}</FieldError> })}
        </div>
    }
}
