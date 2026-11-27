use crate::api::{
    create_variable_fn, delete_variable_fn, get_project_name_fn, list_variables_fn,
    toggle_variable_visibility_fn, update_variable_fn,
};
use crate::shell::{AppShell, BreadcrumbItem, use_auth, use_breadcrumbs};
use crate::ui::{
    BackLink, Badge, BadgeVariant, Button, ButtonSize, ButtonVariant, ConfirmPhraseModal,
    DialogFooter, DialogTitle, FieldError, FormField, Input, Label, Modal, PageHeader,
    PageSubtitle, PageTitle, Table, TableBody, TableCell, TableHead, TableHeader, TableRow,
    TableWrapper, Textarea, use_toast,
};
use domain::{
    VariableCreateInput, VariableDto, VariableType, VariableUpdateInput, field_validation_errors,
};
use garde::Validate;
use icondata as i;
use leptos::prelude::*;
use leptos_icons::Icon;
use leptos_router::hooks::use_params_map;
use leptos_use_clipboard::use_clipboard;
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

#[derive(Clone, Copy, PartialEq, Eq)]
enum VarSortCol {
    Name,
    Type,
    Visible,
}

#[component]
pub fn VariablesPage() -> impl IntoView {
    let auth = use_auth();
    let toast = use_toast();
    let bc = use_breadcrumbs();
    let clipboard = use_clipboard();
    let copy_text = Callback::new(move |text: String| (clipboard.copy)(&text));
    let params = use_params_map();

    let project_id = Memo::new(move |_| {
        params
            .get()
            .get("projectId")
            .and_then(|s| Uuid::parse_str(&s).ok())
    });

    let project_name_res = Resource::new(
        move || project_id.get(),
        |pid| async move {
            match pid {
                Some(id) => get_project_name_fn(id).await.ok(),
                None => None,
            }
        },
    );

    Effect::new(move |_| {
        if let (Some(pid), Some(Some(pname))) = (project_id.get(), project_name_res.get()) {
            bc.set(vec![
                BreadcrumbItem {
                    label: "Projects".to_string(),
                    href: Some("/projects".to_string()),
                },
                BreadcrumbItem {
                    label: pname,
                    href: Some(format!("/projects/{pid}")),
                },
                BreadcrumbItem {
                    label: "Project Variables".to_string(),
                    href: None,
                },
            ]);
        }
    });

    let read_only = move || auth.profile.get().is_some_and(|p| p.is_client());
    let reload = RwSignal::new(0u32);
    let vars_res = Resource::new(
        move || (project_id.get(), reload.get()),
        |(pid, _)| async move {
            match pid {
                Some(id) => list_variables_fn(id).await,
                None => Err(ServerFnError::new("Invalid project ID")),
            }
        },
    );

    let search = RwSignal::new(String::new());
    let sort_col = RwSignal::new(VarSortCol::Name);
    let sort_asc = RwSignal::new(true);
    let revealed = RwSignal::new(HashSet::<Uuid>::new());

    // Modals
    let form_open = RwSignal::new(false);
    let editing = RwSignal::new(None::<VariableDto>);
    let notes_target = RwSignal::new(None::<VariableDto>);
    let toggle_target = RwSignal::new(None::<VariableDto>);
    let delete_target = RwSignal::new(None::<VariableDto>);
    let action_busy = RwSignal::new(false);

    // Form fields
    let f_name = RwSignal::new(String::new());
    let f_type = RwSignal::new(VariableType::Link);
    let f_value = RwSignal::new(String::new());
    let f_notes_team = RwSignal::new(String::new());
    let f_notes_client = RwSignal::new(String::new());
    let f_errors = RwSignal::new(HashMap::<String, String>::new());
    let f_busy = RwSignal::new(false);

    let field_err = move |k: &'static str| Signal::derive(move || f_errors.get().get(k).cloned());
    let has_err = move |k: &'static str| Signal::derive(move || f_errors.get().contains_key(k));

    let open_add = move |_| {
        editing.set(None);
        f_name.set(String::new());
        f_type.set(VariableType::Link);
        f_value.set(String::new());
        f_notes_team.set(String::new());
        f_notes_client.set(String::new());
        f_errors.set(HashMap::new());
        form_open.set(true);
    };

    let open_edit = move |v: VariableDto| {
        f_name.set(v.name.clone());
        f_type.set(v.var_type);
        f_value.set(v.value.clone());
        f_notes_team.set(v.notes_team.clone().unwrap_or_default());
        f_notes_client.set(v.notes_client.clone());
        f_errors.set(HashMap::new());
        editing.set(Some(v));
        form_open.set(true);
    };

    let on_submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if let Some(ed) = editing.get_untracked() {
            let input = VariableUpdateInput {
                variable_id: ed.variable_id,
                name: f_name.get_untracked(),
                var_type: f_type.get_untracked(),
                value: f_value.get_untracked(),
                notes_team: f_notes_team.get_untracked(),
                notes_client: f_notes_client.get_untracked(),
            };
            if let Err(rep) = input.validate() {
                f_errors.set(field_validation_errors(&rep));
                return;
            }
            f_errors.set(HashMap::new());
            f_busy.set(true);
            let vname = input.name.clone();
            leptos::task::spawn_local(async move {
                match update_variable_fn(input).await {
                    Ok(_) => {
                        toast.success("Variable Updated", format!("\"{vname}\" has been updated."));
                        form_open.set(false);
                        reload.update(|n| *n += 1);
                    }
                    Err(e) => toast.error("Save Failed", e.to_string()),
                }
                f_busy.set(false);
            });
        } else {
            let Some(pid) = project_id.get_untracked() else {
                return;
            };
            let input = VariableCreateInput {
                project_id: pid,
                name: f_name.get_untracked(),
                var_type: f_type.get_untracked(),
                value: f_value.get_untracked(),
                notes_team: f_notes_team.get_untracked(),
                notes_client: f_notes_client.get_untracked(),
            };
            if let Err(rep) = input.validate() {
                f_errors.set(field_validation_errors(&rep));
                return;
            }
            f_errors.set(HashMap::new());
            f_busy.set(true);
            let vname = input.name.clone();
            leptos::task::spawn_local(async move {
                match create_variable_fn(input).await {
                    Ok(_) => {
                        toast.success("Variable Added", format!("\"{vname}\" has been added."));
                        form_open.set(false);
                        reload.update(|n| *n += 1);
                    }
                    Err(e) => toast.error("Save Failed", e.to_string()),
                }
                f_busy.set(false);
            });
        }
    };

    let toggle_sort = move |col: VarSortCol| {
        if sort_col.get_untracked() == col {
            sort_asc.update(|a| *a = !*a);
        } else {
            sort_col.set(col);
            sort_asc.set(true);
        }
    };

    view! {
        <AppShell>
            {move || {
                let back = project_id.get().map(|id| format!("/projects/{id}")).unwrap_or_else(|| "/projects".into());
                view! { <BackLink href=back /> }
            }}

            <div class="space-y-6">
                <PageHeader>
                    <div>
                        <PageTitle>"Project Variables"</PageTitle>
                        <PageSubtitle>"Manage and share project passwords, credentials, and keys."</PageSubtitle>
                    </div>
                </PageHeader>

                <div class="flex flex-wrap items-center justify-between gap-3">
                    <div class="relative w-full max-w-sm">
                        <span class="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-muted-foreground">
                            <Icon icon=i::LuSearch width="16" height="16" />
                        </span>
                        <Input
                            value=search
                            r#type="search"
                            placeholder="Search variables by name or value..."
                            class="pl-9"
                        />
                    </div>
                    <Show when=move || !read_only()>
                        <Button attr:r#type="button" on:click=open_add>
                            <Icon icon=i::LuPlus width="16" height="16" />
                            <span>"Add Variable"</span>
                        </Button>
                    </Show>
                </div>

                <TableWrapper>
                    <Table>
                        <TableHeader>
                            <TableRow class="border-t-0 hover:bg-transparent">
                                <TableHead class="cursor-pointer" on:click=move |_| toggle_sort(VarSortCol::Name)>"VARIABLE NAME"</TableHead>
                                <TableHead class="cursor-pointer" on:click=move |_| toggle_sort(VarSortCol::Type)>"TYPE"</TableHead>
                                <TableHead>"VALUE / ADDRESS"</TableHead>
                                <TableHead class="cursor-pointer" on:click=move |_| toggle_sort(VarSortCol::Visible)>"CLIENT VISIBILITY"</TableHead>
                                <TableHead class="text-right">"ACTIONS"</TableHead>
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            <Suspense fallback=|| view! {
                                <TableRow class="hover:bg-transparent">
                                    <TableCell attr:colspan="5" class="py-8 text-center text-muted-foreground">"Loading variables…"</TableCell>
                                </TableRow>
                            }>
                                {move || match vars_res.get() {
                                    None => view! {
                                        <TableRow class="hover:bg-transparent">
                                            <TableCell attr:colspan="5" class="py-8 text-center text-muted-foreground">"Loading variables…"</TableCell>
                                        </TableRow>
                                    }.into_any(),
                                    Some(Err(_)) => view! {
                                        <TableRow class="hover:bg-transparent">
                                            <TableCell attr:colspan="5" class="py-8 text-center text-destructive">
                                                "Failed to load variables for this project. "
                                                <Button
                                                    variant=ButtonVariant::Link
                                                    size=ButtonSize::Sm
                                                    class="h-auto p-0 text-destructive underline"
                                                    attr:r#type="button"
                                                    on:click=move |_| reload.update(|n| *n += 1)
                                                >"Retry"</Button>
                                            </TableCell>
                                        </TableRow>
                                    }.into_any(),
                                    Some(Ok(list)) => {
                                        let q = search.get().trim().to_lowercase();
                                        let mut filtered: Vec<VariableDto> = list
                                            .into_iter()
                                            .filter(|v| {
                                                q.is_empty()
                                                    || v.name.to_lowercase().contains(&q)
                                                    || v.value.to_lowercase().contains(&q)
                                                    || v.var_type.label().to_lowercase().contains(&q)
                                            })
                                            .collect();
                                        let col = sort_col.get();
                                        let asc = sort_asc.get();
                                        filtered.sort_by(|a, b| {
                                            let ord = match col {
                                                VarSortCol::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                                                VarSortCol::Type => a.var_type.label().cmp(b.var_type.label()),
                                                VarSortCol::Visible => a.client_visible.cmp(&b.client_visible),
                                            };
                                            if asc { ord } else { ord.reverse() }
                                        });
                                        if filtered.is_empty() {
                                            return view! {
                                                <TableRow class="hover:bg-transparent">
                                                    <TableCell attr:colspan="5" class="py-8 text-center text-muted-foreground">"No variables found."</TableCell>
                                                </TableRow>
                                            }.into_any();
                                        }
                                        filtered.into_iter().map(|v| {
                                            let vid = v.variable_id;
                                            let val_copy = v.value.clone();
                                            let val_display = v.value.clone();
                                            let v_notes = v.clone();
                                            let v_edit = StoredValue::new(v.clone());
                                            let v_toggle = v.clone();
                                            let v_del = StoredValue::new(v.clone());

                                            let (badge_variant, badge_icon) = match v.var_type {
                                                VariableType::Link => (BadgeVariant::Success, i::LuLink2),
                                                VariableType::Credential => (BadgeVariant::Brand, i::LuKey),
                                                VariableType::Repository => (BadgeVariant::Warning, i::LuCode),
                                            };

                                            view! {
                                                <TableRow>
                                                    <TableCell class="font-medium text-foreground">{v.name.clone()}</TableCell>
                                                    <TableCell>
                                                        <Badge variant=badge_variant>
                                                            <Icon icon=badge_icon width="12" height="12" />
                                                            {v.var_type.label()}
                                                        </Badge>
                                                    </TableCell>
                                                    <TableCell>
                                                        <div class="flex items-center gap-1.5 font-mono text-xs text-foreground">
                                                            <span class="max-w-xs truncate">
                                                                {move || {
                                                                    if revealed.get().contains(&vid) {
                                                                        let chars: Vec<char> = val_display.chars().collect();
                                                                        if chars.len() > 32 {
                                                                            format!("{}…", chars[..32].iter().collect::<String>())
                                                                        } else {
                                                                            val_display.clone()
                                                                        }
                                                                    } else {
                                                                        "••••••••••••••••••••".to_string()
                                                                    }
                                                                }}
                                                            </span>
                                                            <Button
                                                                variant=ButtonVariant::Ghost
                                                                size=ButtonSize::IconXs
                                                                class="text-muted-foreground"
                                                                attr:r#type="button"
                                                                attr:title=move || if revealed.get().contains(&vid) { "Hide value" } else { "Reveal value" }
                                                                on:click=move |_| {
                                                                    revealed.update(|set| {
                                                                        if !set.remove(&vid) { set.insert(vid); }
                                                                    });
                                                                }
                                                            >
                                                                {move || if revealed.get().contains(&vid) {
                                                                    view! { <Icon icon=i::LuEyeOff width="14" height="14" /> }.into_any()
                                                                } else {
                                                                    view! { <Icon icon=i::LuEye width="14" height="14" /> }.into_any()
                                                                }}
                                                            </Button>
                                                            <Button
                                                                variant=ButtonVariant::Ghost
                                                                size=ButtonSize::IconXs
                                                                class="text-muted-foreground"
                                                                attr:r#type="button"
                                                                attr:title="Copy to clipboard"
                                                                on:click=move |_| {
                                                                    copy_text.run(val_copy.clone());
                                                                    toast.success("Copied", "Value copied to clipboard.");
                                                                }
                                                            >
                                                                <Icon icon=i::LuCopy width="14" height="14" />
                                                            </Button>
                                                        </div>
                                                    </TableCell>
                                                    <TableCell>
                                                        <button
                                                            type="button"
                                                            role="switch"
                                                            aria-checked=v.client_visible.to_string()
                                                            disabled=read_only
                                                            class=format!(
                                                                "relative inline-flex h-5 w-9 items-center rounded-full transition-colors disabled:opacity-50 {}",
                                                                if v.client_visible { "bg-brand-600" } else { "bg-neutral-border/40" }
                                                            )
                                                            on:click=move |_| {
                                                                if !read_only() {
                                                                    toggle_target.set(Some(v_toggle.clone()));
                                                                }
                                                            }
                                                        >
                                                            <span class=format!(
                                                                "inline-block h-3.5 w-3.5 transform rounded-full bg-white transition-transform {}",
                                                                if v.client_visible { "translate-x-4.5" } else { "translate-x-1" }
                                                            )></span>
                                                        </button>
                                                    </TableCell>
                                                    <TableCell class="text-right">
                                                        <div class="inline-flex items-center gap-1">
                                                            <Button
                                                                variant=ButtonVariant::Ghost
                                                                size=ButtonSize::IconSm
                                                                class="text-muted-foreground hover:text-foreground"
                                                                attr:r#type="button"
                                                                attr:title="View Notes"
                                                                on:click=move |_| notes_target.set(Some(v_notes.clone()))
                                                            >
                                                                <Icon icon=i::LuFileText width="15" height="15" />
                                                            </Button>
                                                            <Show when=move || !read_only()>
                                                                <Button
                                                                    variant=ButtonVariant::Ghost
                                                                    size=ButtonSize::IconSm
                                                                    class="text-muted-foreground hover:text-brand-600"
                                                                    attr:r#type="button"
                                                                    attr:title="Edit Variable"
                                                                    on:click=move |_| open_edit(v_edit.get_value())
                                                                >
                                                                    <Icon icon=i::LuPencil width="15" height="15" />
                                                                </Button>
                                                                <Button
                                                                    variant=ButtonVariant::Ghost
                                                                    size=ButtonSize::IconSm
                                                                    class="text-muted-foreground hover:bg-red-50 hover:text-destructive"
                                                                    attr:r#type="button"
                                                                    attr:title="Delete Variable"
                                                                    on:click=move |_| delete_target.set(Some(v_del.get_value()))
                                                                >
                                                                    <Icon icon=i::LuTrash2 width="15" height="15" />
                                                                </Button>
                                                            </Show>
                                                        </div>
                                                    </TableCell>
                                                </TableRow>
                                            }
                                        }).collect_view().into_any()
                                    }
                                }}
                            </Suspense>
                        </TableBody>
                    </Table>
                </TableWrapper>
            </div>

            // Add / Edit Variable Modal
            <Modal
                open=Signal::derive(move || form_open.get())
                on_close=Callback::new(move |()| form_open.set(false))
            >
                {move || {
                    let is_edit = editing.get().is_some();
                    view! {
                        <div>
                            <DialogTitle>
                                {if is_edit { "Edit Variable Details" } else { "Add Variable Details" }}
                            </DialogTitle>
                            <form on:submit=on_submit class="mt-4 space-y-4" novalidate>
                                <div>
                                    <div class="flex items-center justify-between mb-1">
                                        <Label required=true class="mb-0">"Name"</Label>
                                        <span class="text-[11px] text-muted-foreground">{move || format!("{} / 20", f_name.get().chars().count())}</span>
                                    </div>
                                    <Input
                                        value=f_name
                                        placeholder="Input Variable Name"
                                        has_error=has_err("name")
                                        attr:maxlength="20"
                                    />
                                    {move || field_err("name").get().map(|m| view! { <FieldError>{m}</FieldError> })}
                                </div>

                                <div>
                                    <Label class="mb-1.5">"Variable Type"</Label>
                                    <div class="grid grid-cols-3 gap-2">
                                        {[
                                            (VariableType::Link, "Link", "border-emerald-400 ring-2 ring-emerald-400/20 bg-emerald-50 text-emerald-800"),
                                            (VariableType::Credential, "Credential", "border-brand-500 ring-2 ring-brand-500/20 bg-brand-50 text-brand-600"),
                                            (VariableType::Repository, "Repository", "border-amber-400 ring-2 ring-amber-400/20 bg-amber-50 text-amber-900"),
                                        ].into_iter().map(|(vt, lbl, active_cls)| {
                                            view! {
                                                <button
                                                    type="button"
                                                    class=move || format!(
                                                        "rounded-md border px-3 py-2 text-xs font-medium cursor-pointer transition-all {}",
                                                        if f_type.get() == vt { active_cls } else { "border-input bg-neutral-surface text-muted-foreground hover:bg-muted" }
                                                    )
                                                    on:click=move |_| f_type.set(vt)
                                                >
                                                    {lbl}
                                                </button>
                                            }
                                        }).collect_view()}
                                    </div>
                                </div>

                                <FormField label="Variable Value/Address" required=true error=field_err("value")>
                                    <Textarea
                                        value=f_value
                                        rows=3
                                        class="font-mono"
                                        placeholder="Enter the URL, repository address, credential, or secret value..."
                                        has_error=has_err("value")
                                        attr:maxlength="4096"
                                    />
                                </FormField>

                                <FormField label="Notes to the Team">
                                    <Textarea
                                        value=f_notes_team
                                        rows=3
                                        placeholder="Add internal notes, instructions, or context visible only to your team..."
                                        attr:maxlength="2000"
                                    />
                                </FormField>

                                <FormField label="Notes to the Client">
                                    <Textarea
                                        value=f_notes_client
                                        rows=3
                                        placeholder="Add information or instructions that your client may want to take note of..."
                                        attr:maxlength="2000"
                                    />
                                </FormField>

                                <DialogFooter class="mt-2">
                                    <Button variant=ButtonVariant::Outline attr:r#type="button" on:click=move |_| form_open.set(false)>"Cancel"</Button>
                                    <Button attr:r#type="submit" attr:disabled=move || f_busy.get()>
                                        {move || if f_busy.get() { "Saving…" } else if is_edit { "Save Changes" } else { "Add Variable Details" }}
                                    </Button>
                                </DialogFooter>
                            </form>
                        </div>
                    }
                }}
            </Modal>

            // Variable Notes Modal (hides Notes to the Team when client_view)
            <Modal
                open=Signal::derive(move || notes_target.get().is_some())
                on_close=Callback::new(move |()| notes_target.set(None))
                max_width="max-w-md"
            >
                {move || notes_target.get().map(|v| view! {
                    <div class="space-y-4">
                        <DialogTitle>"Variable Notes"</DialogTitle>
                        {(!read_only()).then(|| view! {
                            <div>
                                <p class="text-xs font-semibold uppercase tracking-wider text-muted-foreground">"Notes to the Team"</p>
                                <p class="mt-1 rounded-md bg-muted/40 p-3 text-sm text-foreground whitespace-pre-wrap">
                                    {v.notes_team.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| "No team notes provided.".to_string())}
                                </p>
                            </div>
                        })}
                        <div>
                            <p class="text-xs font-semibold uppercase tracking-wider text-muted-foreground">"Notes to the Client"</p>
                            <p class="mt-1 rounded-md bg-muted/40 p-3 text-sm text-foreground whitespace-pre-wrap">
                                {if v.notes_client.is_empty() { "No client notes provided.".to_string() } else { v.notes_client.clone() }}
                            </p>
                        </div>
                        <DialogFooter class="mt-2">
                            <Button variant=ButtonVariant::Outline attr:r#type="button" on:click=move |_| notes_target.set(None)>"Close"</Button>
                        </DialogFooter>
                    </div>
                })}
            </Modal>

            // Visibility Toggle Confirm Modal (type exact variable name)
            <ConfirmPhraseModal
                open=Signal::derive(move || toggle_target.get().is_some())
                title="Confirm Client Visibility Change"
                description=Signal::derive(move || {
                    match toggle_target.get() {
                        Some(v) => {
                            let detail = if v.client_visible {
                                "This will hide the variable from the client portal."
                            } else {
                                "This will make the variable and its client notes visible to your client."
                            };
                            format!("You are about to change client visibility for \"{}\". {detail} Type the variable name to confirm:", v.name)
                        }
                        None => String::new(),
                    }
                })
                phrase=Signal::derive(move || toggle_target.get().map(|v| v.name).unwrap_or_default())
                placeholder="Type variable name"
                confirm_label=Signal::derive(move || {
                    if toggle_target.get().is_some_and(|v| v.client_visible) {
                        "Hide from Client".to_string()
                    } else {
                        "Make Visible".to_string()
                    }
                })
                busy=Signal::derive(move || action_busy.get())
                on_cancel=Callback::new(move |()| toggle_target.set(None))
                on_confirm=Callback::new(move |()| {
                    let Some(v) = toggle_target.get_untracked() else { return; };
                    let next_vis = !v.client_visible;
                    action_busy.set(true);
                    leptos::task::spawn_local(async move {
                        match toggle_variable_visibility_fn(v.variable_id, next_vis).await {
                            Ok(()) => {
                                toast.info(
                                    if next_vis { "Visible to Client" } else { "Hidden from Client" },
                                    format!("\"{}\" client visibility changed.", v.name),
                                );
                                toggle_target.set(None);
                                reload.update(|n| *n += 1);
                            }
                            Err(e) => toast.error("Visibility Change Failed", e.to_string()),
                        }
                        action_busy.set(false);
                    });
                })
            />

            // Delete Variable Confirm Modal (type exact variable name)
            <ConfirmPhraseModal
                open=Signal::derive(move || delete_target.get().is_some())
                title="Delete Variable"
                description=Signal::derive(move || {
                    let name = delete_target.get().map(|v| v.name).unwrap_or_default();
                    format!("This action cannot be undone. This variable will be permanently removed from this project. Type \"{name}\" to confirm:")
                })
                phrase=Signal::derive(move || delete_target.get().map(|v| v.name).unwrap_or_default())
                placeholder="Type variable name"
                confirm_label="Delete Variable"
                destructive=true
                busy=Signal::derive(move || action_busy.get())
                on_cancel=Callback::new(move |()| delete_target.set(None))
                on_confirm=Callback::new(move |()| {
                    let Some(v) = delete_target.get_untracked() else { return; };
                    action_busy.set(true);
                    leptos::task::spawn_local(async move {
                        match delete_variable_fn(v.variable_id).await {
                            Ok(()) => {
                                toast.delete("Variable Deleted", format!("\"{}\" has been deleted.", v.name));
                                delete_target.set(None);
                                reload.update(|n| *n += 1);
                            }
                            Err(e) => toast.error("Delete Failed", e.to_string()),
                        }
                        action_busy.set(false);
                    });
                })
            />
        </AppShell>
    }
}
