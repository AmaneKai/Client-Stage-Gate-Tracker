use crate::api::{approve_contract_fn, delete_contract_fn, get_contract_detail_fn};
use crate::shell::{AppShell, BreadcrumbItem, use_auth, use_breadcrumbs};
use crate::ui::{
    Alert, AlertDescription, AlertTitle, AlertVariant, BackLink, Badge, BadgeVariant, Button,
    ButtonSize, ButtonVariant, Card, CardContent, CardDescription, CardHeader, CardTitle,
    ConfirmPhraseModal, DialogDescription, DialogFooter, DialogTitle, Divider, Empty,
    EmptyDescription, EmptyTitle, FormField, Input, Modal, PageHeader, PageSubtitle, PageTitle,
    fetch_pdf_blob_url, format_date_long, format_datetime_readable, revoke_object_url,
    upload_contract_pdf, use_toast,
};
use domain::{ContractRole, SignatoryDto, derive_initials};
use icondata as i;
use leptos::prelude::*;
use leptos_icons::Icon;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

#[component]
pub fn ContractPage() -> impl IntoView {
    let auth = use_auth();
    let toast = use_toast();
    let bc = use_breadcrumbs();
    let params = use_params_map();

    let project_id = Memo::new(move |_| {
        params
            .get()
            .get("projectId")
            .and_then(|s| Uuid::parse_str(&s).ok())
    });

    let reload = RwSignal::new(0u32);
    let contract_res = Resource::new(
        move || (project_id.get(), reload.get()),
        |(pid, _)| async move {
            match pid {
                Some(id) => get_contract_detail_fn(id).await,
                None => Err(ServerFnError::new("Invalid project ID")),
            }
        },
    );

    Effect::new(move |_| {
        if let Some(Ok(c)) = contract_res.get() {
            bc.set(vec![
                BreadcrumbItem {
                    label: "Projects".to_string(),
                    href: Some("/projects".to_string()),
                },
                BreadcrumbItem {
                    label: c.project_name.clone(),
                    href: Some(format!("/projects/{}", c.project_id)),
                },
                BreadcrumbItem {
                    label: "Contract".to_string(),
                    href: None,
                },
            ]);
        }
    });

    // PDF blob preview & zoom (50% - 200%, 10% step, no #toolbar=0 fragment)
    let blob_url = RwSignal::new(None::<String>);
    let zoom = RwSignal::new(100u32);

    Effect::new(move |_| {
        let pdf_api_url = contract_res
            .get()
            .and_then(|r| r.ok())
            .and_then(|c| c.pdf_url);

        if let Some(old) = blob_url.get_untracked() {
            revoke_object_url(&old);
            blob_url.set(None);
        }

        if let Some(url) = pdf_api_url {
            leptos::task::spawn_local(async move {
                if let Ok(burl) = fetch_pdf_blob_url(&url).await
                    && !burl.is_empty()
                {
                    blob_url.set(Some(burl));
                }
            });
        }
    });

    on_cleanup(move || {
        if let Some(old) = blob_url.get_untracked() {
            revoke_object_url(&old);
        }
    });

    // Upload staging modal
    let staged_file = RwSignal::new_local(None::<web_sys::File>);
    let upload_name = RwSignal::new(String::new());
    let upload_modal_open = RwSignal::new(false);
    let uploading = RwSignal::new(false);
    let pdf_drag_over = RwSignal::new(false);

    // Delete & Approve confirmation modals
    let delete_open = RwSignal::new(false);
    let delete_busy = RwSignal::new(false);
    let approve_open = RwSignal::new(false);
    let approve_busy = RwSignal::new(false);

    #[allow(unused_variables)]
    let on_pick_pdf = move |file: web_sys::File| {
        let name = file.name();
        if !name.to_lowercase().ends_with(".pdf") && file.type_() != "application/pdf" {
            toast.error(
                "Invalid File",
                "That doesn't look like a PDF. Please choose a .pdf file.",
            );
            return;
        }
        let stem = name
            .strip_suffix(".pdf")
            .or_else(|| name.strip_suffix(".PDF"))
            .unwrap_or(&name);
        upload_name.set(stem.chars().take(100).collect());
        staged_file.set(Some(file));
        upload_modal_open.set(true);
    };

    let on_file_change = move |ev: leptos::ev::Event| {
        #[cfg(target_arch = "wasm32")]
        {
            use wasm_bindgen::JsCast;
            if let Some(inp) = ev
                .target()
                .and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok())
            {
                if let Some(f) = inp.files().and_then(|fl| fl.get(0)) {
                    on_pick_pdf(f);
                }
                inp.set_value("");
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = ev;
        }
    };

    let on_drop_pdf = move |ev: leptos::ev::DragEvent| {
        ev.prevent_default();
        pdf_drag_over.set(false);
        #[cfg(target_arch = "wasm32")]
        if let Some(file) = ev
            .data_transfer()
            .and_then(|dt| dt.files())
            .and_then(|fl| fl.get(0))
        {
            on_pick_pdf(file);
        }
    };

    let on_confirm_upload = move |_| {
        let Some(pid) = project_id.get_untracked() else {
            return;
        };
        let Some(file) = staged_file.get_untracked() else {
            return;
        };
        let cname = upload_name.get_untracked().trim().to_string();
        if cname.is_empty() {
            toast.error("Validation Error", "Contract name is required");
            return;
        }
        uploading.set(true);
        leptos::task::spawn_local(async move {
            match upload_contract_pdf(pid, &cname, &file).await {
                Ok(()) => {
                    toast.success(
                        "Contract Uploaded",
                        format!("\"{cname}\" is now the active contract."),
                    );
                    upload_modal_open.set(false);
                    staged_file.set(None);
                    reload.update(|n| *n += 1);
                }
                Err(msg) => toast.error("Upload Failed", msg),
            }
            uploading.set(false);
        });
    };

    view! {
        <AppShell>
            {move || {
                let back = project_id.get().map(|id| format!("/projects/{id}")).unwrap_or_else(|| "/projects".into());
                view! { <BackLink href=back /> }
            }}

            <Suspense fallback=|| view! { <div class="py-12 text-sm text-muted-foreground">"Loading contract..."</div> }>
                {move || match contract_res.get() {
                    None => view! { <div class="py-12 text-sm text-muted-foreground">"Loading contract..."</div> }.into_any(),
                    Some(Err(_)) => view! {
                        <Alert variant=AlertVariant::Destructive>
                            "Failed to load contract. Please try again."
                        </Alert>
                    }.into_any(),
                    Some(Ok(c)) => {
                        // Bug Fix #2: Gate has_contract on file_path.is_some(), not contract_name!
                        let has_contract = c.file_path.is_some();
                        let display_name = c.contract_name.clone().unwrap_or_else(|| "Untitled Contract".to_string());
                        let is_owner = c.is_owner;
                        let viewer_role = c.viewer_role;
                        let both_approved = c.owner_signatory.signed_at.is_some() && c.client_signatory.signed_at.is_some();
                        let already_approved = match viewer_role {
                            Some(ContractRole::Owner) => c.owner_signatory.signed_at.is_some(),
                            Some(ContractRole::Client) => c.client_signatory.signed_at.is_some(),
                            None => false,
                        };
                        let user_full_name = auth
                            .profile
                            .get()
                            .map(|p| {
                                let n = p.full_name();
                                if n.is_empty() { "Yes, I'm Sure".to_string() } else { n }
                            })
                            .unwrap_or_else(|| "Yes, I'm Sure".to_string());

                        let del_name = display_name.clone();
                        let app_name = display_name.clone();
                        let pid = c.project_id;

                        view! {
                            <div class="space-y-6">
                                <PageHeader>
                                    <div>
                                        <PageTitle>{display_name.clone()}</PageTitle>
                                        <PageSubtitle>"Review the document and complete approval below."</PageSubtitle>
                                    </div>
                                </PageHeader>

                                // Executed Banner when both signed
                                {c.executed_at.map(|dt| view! {
                                    <Alert variant=AlertVariant::Success class="items-center px-5 py-4">
                                        <span class="text-emerald-600 shrink-0"><Icon icon=i::LuCircleCheck width="22" height="22" /></span>
                                        <div>
                                            <AlertTitle class="text-sm">"Agreement Fully Executed"</AlertTitle>
                                            <AlertDescription class="text-emerald-800">
                                                {format!("All parties have signed. This agreement is now legally binding. Executed on {}.", format_date_long(dt))}
                                            </AlertDescription>
                                        </div>
                                    </Alert>
                                })}

                                <div class="grid grid-cols-1 gap-6 lg:grid-cols-12">
                                    // Left: ContractViewer
                                    <Card class="lg:col-span-8 overflow-hidden flex flex-col">
                                        {if has_contract {
                                            view! {
                                                <CardHeader class="px-4 py-3 bg-muted/30">
                                                    <div class="flex items-center gap-2">
                                                        <Button
                                                            variant=ButtonVariant::Outline
                                                            size=ButtonSize::Sm
                                                            class="h-7 px-2"
                                                            attr:r#type="button"
                                                            on:click=move |_| zoom.update(|z| *z = (*z).saturating_sub(10).max(50))
                                                        >"−"</Button>
                                                        <Button
                                                            variant=ButtonVariant::Outline
                                                            size=ButtonSize::Sm
                                                            class="h-7 px-2.5 font-mono"
                                                            attr:r#type="button"
                                                            on:click=move |_| zoom.set(100)
                                                        >
                                                            {move || format!("{}%", zoom.get())}
                                                        </Button>
                                                        <Button
                                                            variant=ButtonVariant::Outline
                                                            size=ButtonSize::Sm
                                                            class="h-7 px-2"
                                                            attr:r#type="button"
                                                            on:click=move |_| zoom.update(|z| *z = (*z + 10).min(200))
                                                        >"+"</Button>
                                                    </div>
                                                    {is_owner.then(|| view! {
                                                        <div class="flex items-center gap-2">
                                                            <label class="inline-flex h-8 items-center gap-1.5 rounded-md border border-input bg-neutral-surface px-3 text-xs font-medium shadow-xs hover:bg-muted cursor-pointer">
                                                                <Icon icon=i::LuUpload width="13" height="13" />
                                                                <span>"Replace PDF"</span>
                                                                <input
                                                                    type="file"
                                                                    accept="application/pdf,.pdf"
                                                                    class="hidden"
                                                                    on:change=on_file_change
                                                                />
                                                            </label>
                                                            <Button
                                                                variant=ButtonVariant::DestructiveOutline
                                                                size=ButtonSize::Sm
                                                                attr:r#type="button"
                                                                on:click=move |_| delete_open.set(true)
                                                            >
                                                                <Icon icon=i::LuTrash2 width="13" height="13" />
                                                                <span>"Delete"</span>
                                                            </Button>
                                                        </div>
                                                    })}
                                                </CardHeader>
                                                <div class="flex-1 min-h-[620px] overflow-auto bg-muted/20 p-4">
                                                    {move || match blob_url.get() {
                                                        Some(url) => view! {
                                                            <div
                                                                class="mx-auto origin-top transition-transform"
                                                                style=move || format!("width: {}%; height: 640px;", zoom.get())
                                                            >
                                                                // Blob-rendered <embed> with NO #toolbar=0 fragment
                                                                <embed
                                                                    src=url
                                                                    type="application/pdf"
                                                                    class="h-full w-full rounded border border-border bg-white"
                                                                />
                                                            </div>
                                                        }.into_any(),
                                                        None => view! {
                                                            <div class="flex h-full min-h-[500px] items-center justify-center text-sm text-muted-foreground">
                                                                "Loading PDF preview…"
                                                            </div>
                                                        }.into_any(),
                                                    }}
                                                </div>
                                            }.into_any()
                                        } else {
                                            view! {
                                                <div
                                                    class=move || format!(
                                                        "flex-1 transition-colors {}",
                                                        if is_owner && pdf_drag_over.get() {
                                                            "rounded-lg border-2 border-dashed border-brand-500 bg-brand-10/60"
                                                        } else {
                                                            ""
                                                        }
                                                    )
                                                    on:dragover=move |ev| {
                                                        if is_owner {
                                                            ev.prevent_default();
                                                            if !pdf_drag_over.get_untracked() {
                                                                pdf_drag_over.set(true);
                                                            }
                                                        }
                                                    }
                                                    on:dragleave=move |_| {
                                                        if pdf_drag_over.get_untracked() {
                                                            pdf_drag_over.set(false);
                                                        }
                                                    }
                                                    on:drop=move |ev| {
                                                        if is_owner {
                                                            on_drop_pdf(ev);
                                                        } else {
                                                            ev.prevent_default();
                                                        }
                                                    }
                                                >
                                                    <Empty class="min-h-[480px] border-0 bg-transparent p-10">
                                                        <span class="text-brand-200"><Icon icon=i::LuFileText width="48" height="48" /></span>
                                                        {if is_owner {
                                                            view! {
                                                                <div class="mt-2 space-y-2 max-w-sm">
                                                                    <EmptyTitle class="text-base">"Click to upload or drag and drop a PDF"</EmptyTitle>
                                                                    <EmptyDescription>
                                                                        "Select a document from your computer to preview and prepare for signing here."
                                                                    </EmptyDescription>
                                                                    <label class="mt-4 inline-flex h-9 items-center gap-2 rounded-md bg-brand-600 hover:bg-brand-500 px-4 text-sm font-medium text-neutral-surface shadow-xs cursor-pointer">
                                                                        <Icon icon=i::LuUpload width="15" height="15" />
                                                                        <span>"Upload Contract"</span>
                                                                        <input
                                                                            type="file"
                                                                            accept="application/pdf,.pdf"
                                                                            class="hidden"
                                                                            on:change=on_file_change
                                                                        />
                                                                    </label>
                                                                </div>
                                                            }.into_any()
                                                        } else {
                                                            view! {
                                                                <div class="mt-2 space-y-1">
                                                                    <EmptyTitle class="text-base">"No contract document has been uploaded yet."</EmptyTitle>
                                                                    <EmptyDescription>"Only the Project Owner can upload the contract."</EmptyDescription>
                                                                </div>
                                                            }.into_any()
                                                        }}
                                                    </Empty>
                                                </div>
                                            }.into_any()
                                        }}
                                    </Card>

                                    // Right: ContractApprovalCard (Bug Fix #2: real signatories, read-only for team, button hidden once approved)
                                    <div class="lg:col-span-4">
                                        <Card>
                                            <CardContent class="p-6 space-y-5">
                                                <div>
                                                    <CardTitle>"Approve Contract"</CardTitle>
                                                    <CardDescription class="mt-1">
                                                        "Both the Project Owner and the Client must approve before the project can begin."
                                                    </CardDescription>
                                                </div>

                                                <div class="space-y-4">
                                                    <SignatoryRow sig=c.owner_signatory.clone() />
                                                    <SignatoryRow sig=c.client_signatory.clone() />
                                                </div>

                                                {if both_approved {
                                                    view! {
                                                        <Alert variant=AlertVariant::Success class="px-3.5 py-2.5 text-xs font-medium">
                                                            "Both parties have approved."
                                                        </Alert>
                                                    }.into_any()
                                                } else if already_approved {
                                                    let other = match viewer_role {
                                                        Some(ContractRole::Owner) => "Client",
                                                        _ => "Project Owner",
                                                    };
                                                    view! {
                                                        <Alert variant=AlertVariant::Info class="px-3.5 py-2.5 text-xs font-medium">
                                                            {format!("You have approved. Awaiting {other} approval.")}
                                                        </Alert>
                                                    }.into_any()
                                                } else if let Some(role) = viewer_role {
                                                    if has_contract {
                                                        view! {
                                                            <div class="space-y-3">
                                                                <Divider />
                                                                <p class="text-xs text-muted-foreground">
                                                                    {format!("Please review the document and confirm your approval as the {}.", role.label())}
                                                                </p>
                                                                <Button
                                                                    size=ButtonSize::Full
                                                                    class="h-10"
                                                                    attr:r#type="button"
                                                                    on:click=move |_| approve_open.set(true)
                                                                >
                                                                    {format!("Approve as {}", role.label())}
                                                                </Button>
                                                            </div>
                                                        }.into_any()
                                                    } else {
                                                        view! {
                                                            <Alert variant=AlertVariant::Default class="border-transparent bg-muted/50 px-3.5 py-2.5 text-xs text-muted-foreground">
                                                                "This project does not have a uploaded contract file."
                                                            </Alert>
                                                        }.into_any()
                                                    }
                                                } else {
                                                    view! {
                                                        <Alert variant=AlertVariant::Default class="border-transparent bg-muted/50 px-3.5 py-2.5 text-xs text-muted-foreground">
                                                            "Read-only view. Only the Project Owner and Client can approve this contract."
                                                        </Alert>
                                                    }.into_any()
                                                }}
                                            </CardContent>
                                        </Card>
                                    </div>
                                </div>

                                // Confirm Delete Contract Modal (Bug Fix #2: displays actual contract name)
                                <ConfirmPhraseModal
                                    open=Signal::derive(move || delete_open.get())
                                    title="Confirm Contract Deletion"
                                    description=Signal::derive(move || format!(
                                        "You're about to permanently delete {del_name} from this project. This action will also remove all associated signatures from the contract. To proceed, type \"Yes, I'm Sure\" below."
                                    ))
                                    phrase="Yes, I'm Sure"
                                    placeholder="Yes, I'm Sure"
                                    confirm_label="Delete Contract"
                                    destructive=true
                                    busy=Signal::derive(move || delete_busy.get())
                                    on_cancel=Callback::new(move |()| delete_open.set(false))
                                    on_confirm=Callback::new(move |()| {
                                        delete_busy.set(true);
                                        leptos::task::spawn_local(async move {
                                            match delete_contract_fn(pid).await {
                                                Ok(()) => {
                                                    toast.delete("Contract Deleted", "Contract and signatures have been removed.");
                                                    delete_open.set(false);
                                                    reload.update(|n| *n += 1);
                                                }
                                                Err(e) => toast.error("Action Failed", e.to_string()),
                                            }
                                            delete_busy.set(false);
                                        });
                                    })
                                />

                                // Confirm Approve Contract Modal (type full name)
                                {viewer_role.map(|role| {
                                    let role_lbl = role.label().to_string();
                                    let role_lbl_btn = role_lbl.clone();
                                    let role_lbl_toast = role_lbl.clone();
                                    view! {
                                        <ConfirmPhraseModal
                                            open=Signal::derive(move || approve_open.get())
                                            title="Confirm Contract Approval"
                                            description=Signal::derive(move || format!(
                                                "You are about to approve the contract \"{app_name}\" as the {role_lbl}. To confirm your agreement, type your name below."
                                            ))
                                            phrase=user_full_name.clone()
                                            placeholder="Your name here"
                                            confirm_label=format!("Approve as {role_lbl_btn}")
                                            busy=Signal::derive(move || approve_busy.get())
                                            on_cancel=Callback::new(move |()| approve_open.set(false))
                                            on_confirm=Callback::new(move |()| {
                                                approve_busy.set(true);
                                                let rl = role_lbl_toast.clone();
                                                leptos::task::spawn_local(async move {
                                                    match approve_contract_fn(pid, role).await {
                                                        Ok(()) => {
                                                            toast.success(
                                                                "Contract Approved",
                                                                format!("Your approval as the {rl} has been recorded."),
                                                            );
                                                            approve_open.set(false);
                                                            reload.update(|n| *n += 1);
                                                        }
                                                        Err(e) => toast.error("Action Failed", e.to_string()),
                                                    }
                                                    approve_busy.set(false);
                                                });
                                            })
                                        />
                                    }
                                })}
                            </div>
                        }.into_any()
                    }
                }}
            </Suspense>

            // Upload Staging Modal
            <Modal
                open=Signal::derive(move || upload_modal_open.get())
                on_close=Callback::new(move |()| { upload_modal_open.set(false); staged_file.set(None); })
                max_width="max-w-md"
            >
                <div class="space-y-4">
                    <div>
                        <DialogTitle>"Upload this as the contract?"</DialogTitle>
                        <DialogDescription class="mt-2 text-sm">
                            {move || format!(
                                "{} will become the active contract between you and the client. The client will be able to see this document right away.",
                                if upload_name.get().trim().is_empty() { "This document".to_string() } else { upload_name.get() }
                            )}
                        </DialogDescription>
                    </div>
                    <FormField label="Contract name">
                        <Input
                            value=upload_name
                            placeholder="e.g. Input Contract Name here"
                            attr:maxlength="100"
                        />
                    </FormField>
                    <DialogFooter class="mt-2">
                        <Button
                            variant=ButtonVariant::Outline
                            attr:r#type="button"
                            on:click=move |_| { upload_modal_open.set(false); staged_file.set(None); }
                        >"Cancel"</Button>
                        <Button
                            attr:r#type="button"
                            attr:disabled=move || uploading.get()
                            on:click=on_confirm_upload
                        >
                            {move || if uploading.get() { "Uploading…" } else { "Yes, upload" }}
                        </Button>
                    </DialogFooter>
                </div>
            </Modal>
        </AppShell>
    }
}

#[component]
fn SignatoryRow(sig: SignatoryDto) -> impl IntoView {
    let initials = sig
        .initials
        .clone()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| derive_initials(&sig.party_name));
    let approved = sig.signed_at.is_some();

    view! {
        <div class="rounded-md border border-border p-3.5 space-y-2.5">
            <div class="flex items-center justify-between gap-3">
                <div class="flex items-center gap-3 min-w-0">
                    <span
                        class="flex h-9 w-9 shrink-0 items-center justify-center rounded-full text-xs font-bold"
                        style="background-color: #EAEDFF; color: #131B2E;"
                    >
                        {if initials.is_empty() { "?".to_string() } else { initials }}
                    </span>
                    <div class="min-w-0">
                        <p class="text-sm font-semibold text-foreground truncate">{sig.party_name}</p>
                        <p class="text-[11px] text-muted-foreground">{sig.role_label}</p>
                    </div>
                </div>
                <Badge variant=if approved { BadgeVariant::Success } else { BadgeVariant::Warning }>
                    {if approved { "Approved" } else { "Pending" }}
                </Badge>
            </div>

            {sig.signed_at.map(|dt| view! {
                <p class="text-[11px] text-muted-foreground">
                    {format!("Approved {}", format_datetime_readable(dt))}
                </p>
            })}

            {sig.signed_name.map(|name| view! {
                <CursiveSignatureBox name=name />
            })}
        </div>
    }
}

/// Renders the signer's full name directly in 'Great Vibes', cursive so the browser always uses the
/// loaded webfont without permanently baking a fallback font into a canvas PNG.
#[component]
fn CursiveSignatureBox(name: String) -> impl IntoView {
    view! {
        <div
            aria-label="Digital signature"
            class="rounded border border-dashed border-lavender-300 bg-neutral-surface-subtle px-3 py-2 flex items-center justify-center min-h-14 select-none"
        >
            <span
                class="leading-tight tracking-wide truncate max-w-full"
                style="font-family: 'Great Vibes', cursive; font-size: 30px; color: #181724;"
            >
                {name}
            </span>
        </div>
    }
}
