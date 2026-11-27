use crate::api::{create_client_fn, list_clients_fn, regenerate_client_code_fn, update_client_fn};
use crate::shell::{AppShell, use_auth};
use crate::ui::{
    Button, ButtonSize, ButtonVariant, DialogDescription, DialogFooter, DialogTitle, Empty,
    EmptyTitle, FormField, Input, Label, Modal, PageHeader, PageSubtitle, PageTitle, PhoneInput,
    Table, TableBody, TableCell, TableHead, TableHeader, TableRow, TableWrapper, Textarea,
    use_toast,
};
use domain::{
    ClientCreateInput, ClientSummaryDto, ClientUpdateInput, field_validation_errors, format_tin,
};
use garde::Validate;
use icondata as i;
use leptos::prelude::*;
use leptos_icons::Icon;
use leptos_router::hooks::use_navigate;
use leptos_use_clipboard::use_clipboard;
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ClientSortCol {
    Name,
    Tin,
    Email,
    Contact,
    Address,
}

#[component]
fn InviteCodeBox(
    #[prop(into)] label: String,
    #[prop(into)] code: String,
    on_copy: Callback<String>,
) -> impl IntoView {
    let code_val = StoredValue::new(code.clone());
    view! {
        <div>
            <Label class="text-muted-foreground">{label}</Label>
            <div class="flex items-center gap-2">
                <code class="flex-1 rounded-md border border-brand-200 bg-brand-10 px-3 py-2.5 text-center font-mono text-base font-semibold tracking-widest text-brand-600">
                    {code}
                </code>
                <Button
                    variant=ButtonVariant::Outline
                    size=ButtonSize::Icon
                    attr:r#type="button"
                    attr:aria-label="Copy invite code"
                    on:click=move |_| on_copy.run(code_val.get_value())
                >
                    <Icon icon=i::LuCopy width="16" height="16" />
                </Button>
            </div>
        </div>
    }
}

#[component]
pub fn ClientsPage() -> impl IntoView {
    let auth = use_auth();
    let navigate = use_navigate();
    let toast = use_toast();
    let clipboard = use_clipboard();
    let copy_text = Callback::new(move |text: String| (clipboard.copy)(&text));

    // Redirect clients away from /clients immediately
    Effect::new(move |_| {
        if let Some(p) = auth.profile.get()
            && p.is_client()
        {
            navigate("/dashboard", Default::default());
        }
    });

    let is_owner = move || auth.profile.get().is_some_and(|p| p.is_department_owner());

    let reload = RwSignal::new(0u32);
    let clients_res = Resource::new(
        move || reload.get(),
        |_| async move { list_clients_fn().await },
    );

    let search = RwSignal::new(String::new());
    let sort_col = RwSignal::new(ClientSortCol::Name);
    let sort_asc = RwSignal::new(true);

    // Modals state
    let form_open = RwSignal::new(false);
    let editing_client = RwSignal::new(None::<ClientSummaryDto>);
    let created_code_view = RwSignal::new(None::<(String, String)>);

    let code_modal_client = RwSignal::new(None::<(uuid::Uuid, String)>);
    let regenerated_code = RwSignal::new(None::<String>);
    let regen_loading = RwSignal::new(false);
    let regen_error = RwSignal::new(None::<String>);
    let copied_inline = RwSignal::new(false);

    let members_modal_client = RwSignal::new(None::<ClientSummaryDto>);

    // Form fields
    let f_name = RwSignal::new(String::new());
    let f_tin = RwSignal::new(String::new());
    let f_email = RwSignal::new(String::new());
    let f_phone = RwSignal::new(String::new());
    let f_address = RwSignal::new(String::new());
    let f_errors = RwSignal::new(HashMap::<String, String>::new());
    let f_submitting = RwSignal::new(false);

    let err_for = move |k: &'static str| Signal::derive(move || f_errors.get().get(k).cloned());
    let has_err = move |k: &'static str| Signal::derive(move || f_errors.get().contains_key(k));

    let open_add = move |_| {
        editing_client.set(None);
        created_code_view.set(None);
        for sig in [f_name, f_tin, f_email, f_phone, f_address] {
            sig.set(String::new());
        }
        f_errors.set(HashMap::new());
        form_open.set(true);
    };

    let open_edit = move |c: ClientSummaryDto| {
        created_code_view.set(None);
        f_name.set(c.client_name.clone());
        f_tin.set(c.tin.clone());
        f_email.set(c.email.clone());
        f_phone.set(c.phone.clone());
        f_address.set(c.billing_address.clone());
        f_errors.set(HashMap::new());
        editing_client.set(Some(c));
        form_open.set(true);
    };

    let open_regen = move |cid: uuid::Uuid, cname: String| {
        code_modal_client.set(Some((cid, cname)));
        regenerated_code.set(None);
        regen_error.set(None);
        copied_inline.set(false);
        regen_loading.set(true);
        leptos::task::spawn_local(async move {
            match regenerate_client_code_fn(cid).await {
                Ok(res) => {
                    regenerated_code.set(Some(res.invite_code));
                    reload.update(|n| *n += 1);
                }
                Err(e) => regen_error.set(Some(e.to_string())),
            }
            regen_loading.set(false);
        });
    };

    let on_submit_form = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if let Some(ed) = editing_client.get_untracked() {
            let input = ClientUpdateInput {
                client_id: ed.client_id,
                client_name: f_name.get_untracked(),
                tin: f_tin.get_untracked(),
                billing_address: f_address.get_untracked(),
                email: f_email.get_untracked(),
                phone: f_phone.get_untracked(),
            };
            if let Err(rep) = input.validate() {
                f_errors.set(field_validation_errors(&rep));
                return;
            }
            f_errors.set(HashMap::new());
            f_submitting.set(true);
            let cname = input.client_name.clone();
            leptos::task::spawn_local(async move {
                match update_client_fn(input).await {
                    Ok(_) => {
                        toast.success(
                            "Client Updated",
                            format!("\"{cname}\" has been updated successfully."),
                        );
                        form_open.set(false);
                        reload.update(|n| *n += 1);
                    }
                    Err(e) => toast.error("Update Failed", e.to_string()),
                }
                f_submitting.set(false);
            });
        } else {
            let input = ClientCreateInput {
                client_name: f_name.get_untracked(),
                tin: f_tin.get_untracked(),
                billing_address: f_address.get_untracked(),
                email: f_email.get_untracked(),
                phone: f_phone.get_untracked(),
            };
            if let Err(rep) = input.validate() {
                f_errors.set(field_validation_errors(&rep));
                return;
            }
            f_errors.set(HashMap::new());
            f_submitting.set(true);
            let cname = input.client_name.clone();
            leptos::task::spawn_local(async move {
                match create_client_fn(input).await {
                    Ok(res) => {
                        toast.success(
                            "Client Added",
                            format!("\"{cname}\" has been created successfully."),
                        );
                        created_code_view.set(Some((cname, res.invite_code)));
                        reload.update(|n| *n += 1);
                    }
                    Err(e) => toast.error("Creation Failed", e.to_string()),
                }
                f_submitting.set(false);
            });
        }
    };

    let toggle_sort = move |col: ClientSortCol| {
        if sort_col.get_untracked() == col {
            sort_asc.update(|a| *a = !*a);
        } else {
            sort_col.set(col);
            sort_asc.set(true);
        }
    };

    view! {
        <AppShell>
            <div class="space-y-6">
                <PageHeader>
                    <div>
                        <PageTitle>"Clients"</PageTitle>
                        <PageSubtitle>"View the clients your company is working with."</PageSubtitle>
                    </div>
                </PageHeader>

                <div class="flex flex-wrap items-center justify-between gap-3">
                    <div class="relative w-full max-w-sm">
                        <span class="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-muted-foreground">
                            <Icon icon=i::LuSearch width="16" height="16" />
                        </span>
                        <Input value=search r#type="search" placeholder="Search for client name..." class="pl-9 pr-3" />
                    </div>
                    <Show when=is_owner>
                        <Button attr:r#type="button" on:click=open_add>
                            <Icon icon=i::LuPlus width="16" height="16" />
                            <span>"Add Client"</span>
                        </Button>
                    </Show>
                </div>

                <TableWrapper>
                    <Table>
                        <TableHeader>
                            <TableRow class="border-t-0 hover:bg-transparent">
                                <TableHead class="py-3 cursor-pointer" on:click=move |_| toggle_sort(ClientSortCol::Name)>"CLIENT NAME"</TableHead>
                                <TableHead class="py-3 cursor-pointer" on:click=move |_| toggle_sort(ClientSortCol::Tin)>"TIN"</TableHead>
                                <TableHead class="py-3 cursor-pointer" on:click=move |_| toggle_sort(ClientSortCol::Email)>"EMAIL"</TableHead>
                                <TableHead class="py-3 cursor-pointer" on:click=move |_| toggle_sort(ClientSortCol::Contact)>"CONTACT"</TableHead>
                                <TableHead class="py-3 cursor-pointer" on:click=move |_| toggle_sort(ClientSortCol::Address)>"BILLING ADDRESS"</TableHead>
                                <Show when=is_owner><TableHead class="py-3">"COMPANY CODE"</TableHead></Show>
                                <TableHead class="py-3 text-right">"ACTIONS"</TableHead>
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            <Suspense fallback=|| view! {
                                <TableRow class="hover:bg-transparent"><TableCell attr:colspan="7" class="py-8 text-center text-muted-foreground">"Loading..."</TableCell></TableRow>
                            }>
                                {move || match clients_res.get() {
                                    None => view! {
                                        <TableRow class="hover:bg-transparent"><TableCell attr:colspan="7" class="py-8 text-center text-muted-foreground">"Loading..."</TableCell></TableRow>
                                    }.into_any(),
                                    Some(Err(e)) => view! {
                                        <TableRow class="hover:bg-transparent"><TableCell attr:colspan="7" class="py-8 text-center text-destructive">{e.to_string()}</TableCell></TableRow>
                                    }.into_any(),
                                    Some(Ok(list)) => {
                                        let q = search.get().trim().to_lowercase();
                                        let mut filtered: Vec<ClientSummaryDto> = list
                                            .into_iter()
                                            .filter(|c| q.is_empty() || c.client_name.to_lowercase().contains(&q))
                                            .collect();
                                        let col = sort_col.get();
                                        let asc = sort_asc.get();
                                        filtered.sort_by(|a, b| {
                                            let ord = match col {
                                                ClientSortCol::Name => a.client_name.to_lowercase().cmp(&b.client_name.to_lowercase()),
                                                ClientSortCol::Tin => a.tin.cmp(&b.tin),
                                                ClientSortCol::Email => a.email.cmp(&b.email),
                                                ClientSortCol::Contact => a.phone.cmp(&b.phone),
                                                ClientSortCol::Address => a.billing_address.cmp(&b.billing_address),
                                            };
                                            if asc { ord } else { ord.reverse() }
                                        });
                                        if filtered.is_empty() {
                                            return view! {
                                                <TableRow class="hover:bg-transparent">
                                                    <TableCell attr:colspan="7" class="py-6">
                                                        <Empty class="border-0 bg-transparent py-2">
                                                            <EmptyTitle class="font-normal text-muted-foreground">"No results found."</EmptyTitle>
                                                        </Empty>
                                                    </TableCell>
                                                </TableRow>
                                            }.into_any();
                                        }
                                        filtered.into_iter().map(|c| {
                                            let c_members = c.clone();
                                            let c_edit = StoredValue::new(c.clone());
                                            let cid = c.client_id;
                                            let cname = StoredValue::new(c.client_name.clone());
                                            let has_code = c.has_invite_code;
                                            view! {
                                                <TableRow>
                                                    <TableCell class="font-medium text-foreground">{c.client_name}</TableCell>
                                                    <TableCell class="font-mono text-muted-foreground">{c.tin}</TableCell>
                                                    <TableCell class="text-muted-foreground">{c.email}</TableCell>
                                                    <TableCell class="text-muted-foreground">{c.phone}</TableCell>
                                                    <TableCell class="text-muted-foreground">{c.billing_address}</TableCell>
                                                    <Show when=is_owner>
                                                        <TableCell>
                                                            <div class="flex items-center gap-2">
                                                                <span class="font-mono text-muted-foreground">{if has_code { "••••••" } else { "—" }}</span>
                                                                <Button
                                                                    variant=ButtonVariant::Ghost
                                                                    size=ButtonSize::IconXs
                                                                    class="text-muted-foreground hover:text-brand-600"
                                                                    attr:r#type="button"
                                                                    attr:aria-label="Regenerate invite code"
                                                                    attr:title="Regenerate invite code"
                                                                    on:click=move |_| open_regen(cid, cname.get_value())
                                                                >
                                                                    <Icon icon=i::LuRefreshCw width="14" height="14" />
                                                                </Button>
                                                            </div>
                                                        </TableCell>
                                                    </Show>
                                                    <TableCell class="text-right">
                                                        <div class="inline-flex items-center gap-1">
                                                            <Button
                                                                variant=ButtonVariant::Ghost
                                                                size=ButtonSize::IconSm
                                                                class="text-muted-foreground hover:text-foreground"
                                                                attr:r#type="button"
                                                                attr:aria-label="View team members"
                                                                attr:title="View team members"
                                                                on:click=move |_| members_modal_client.set(Some(c_members.clone()))
                                                            >
                                                                <Icon icon=i::LuUsers width="15" height="15" />
                                                            </Button>
                                                            <Show when=is_owner>
                                                                <Button
                                                                    variant=ButtonVariant::Ghost
                                                                    size=ButtonSize::IconSm
                                                                    class="text-muted-foreground hover:text-brand-600"
                                                                    attr:r#type="button"
                                                                    attr:aria-label="Edit client"
                                                                    attr:title="Edit client"
                                                                    on:click=move |_| open_edit(c_edit.get_value())
                                                                >
                                                                    <Icon icon=i::LuPencil width="15" height="15" />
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

            // Add/Edit Client Modal (+ one-time invite code screen)
            <Modal
                open=Signal::derive(move || form_open.get())
                on_close=Callback::new(move |()| form_open.set(false))
            >
                {move || match created_code_view.get() {
                    Some((cname, code)) => view! {
                        <div class="space-y-4">
                            <DialogTitle>"Client Added"</DialogTitle>
                            <DialogDescription class="text-sm">
                                "Client created. Share this invite code with the client's employees so they can create their accounts — it is shown only once."
                            </DialogDescription>
                            <InviteCodeBox
                                label=format!("{cname} Invite Code")
                                code=code
                                on_copy=Callback::new(move |val: String| {
                                    copy_text.run(val);
                                    toast.success("Copied", "Invite code copied to clipboard.");
                                })
                            />
                            <DialogFooter class="mt-2">
                                <Button attr:r#type="button" on:click=move |_| form_open.set(false)>"Done"</Button>
                            </DialogFooter>
                        </div>
                    }.into_any(),
                    None => {
                        let is_edit = editing_client.get().is_some();
                        view! {
                            <div>
                                <DialogTitle>{if is_edit { "Edit Client Details" } else { "Add Client" }}</DialogTitle>
                                <DialogDescription class="text-sm">
                                    {if is_edit { "Update the client information below." } else { "Fill in the details to add a new client." }}
                                </DialogDescription>
                                <form on:submit=on_submit_form class="mt-4 space-y-4" novalidate>
                                    <FormField label="Client Name" required=true error=err_for("client_name")>
                                        <Input value=f_name placeholder="Acme Corp" attr:maxlength="40" has_error=has_err("client_name") />
                                    </FormField>
                                    <FormField label="TIN" required=true error=err_for("tin")>
                                        <Input
                                            value=f_tin
                                            placeholder="855-036-067-089"
                                            class="font-mono"
                                            attr:maxlength="15"
                                            has_error=has_err("tin")
                                            on_input_cb=Callback::new(move |v: String| f_tin.set(format_tin(&v)))
                                        />
                                    </FormField>
                                    <FormField label="Email" required=true error=err_for("email")>
                                        <Input value=f_email r#type="email" placeholder="contact@client.com" has_error=has_err("email") />
                                    </FormField>
                                    <FormField label="Contact Number" html_for="client-form-phone" required=true error=err_for("phone")>
                                        <PhoneInput id="client-form-phone" value=f_phone has_error=has_err("phone") />
                                    </FormField>
                                    <FormField label="Billing Address" required=true error=err_for("billing_address")>
                                        <Textarea value=f_address rows=4 placeholder="4050 Oz Street" attr:maxlength="120" has_error=has_err("billing_address") />
                                    </FormField>
                                    <DialogFooter class="mt-2">
                                        <Button variant=ButtonVariant::Outline attr:r#type="button" on:click=move |_| form_open.set(false)>"Cancel"</Button>
                                        <Button attr:r#type="submit" attr:disabled=move || f_submitting.get()>
                                            {if is_edit { "Save Changes" } else { "Add Client" }}
                                        </Button>
                                    </DialogFooter>
                                </form>
                            </div>
                        }.into_any()
                    }
                }}
            </Modal>

            // Regenerate Invite Code Modal
            <Modal
                open=Signal::derive(move || code_modal_client.get().is_some())
                on_close=Callback::new(move |()| code_modal_client.set(None))
                max_width="max-w-md"
            >
                {move || {
                    let cname = StoredValue::new(
                        code_modal_client.get().map(|(_, n)| n).unwrap_or_default(),
                    );
                    view! {
                        <div class="space-y-4">
                            <DialogTitle>"Generate Invite Code"</DialogTitle>
                            <DialogDescription class="text-sm">
                                {move || if regen_loading.get() {
                                    "Generating a new code… (the previous code is invalidated)".to_string()
                                } else if let Some(err) = regen_error.get() {
                                    err
                                } else if regenerated_code.get().is_some() {
                                    "This code is shown ONCE. Share it with the client's employees so they can create their accounts.".to_string()
                                } else {
                                    "A new code will invalidate the previous one.".to_string()
                                }}
                            </DialogDescription>
                            {move || regenerated_code.get().map(|code| view! {
                                <div>
                                    <InviteCodeBox
                                        label=format!("{} Invite Code", cname.get_value())
                                        code=code
                                        on_copy=Callback::new(move |val: String| {
                                            copy_text.run(val);
                                            copied_inline.set(true);
                                            toast.success("Copied", "Invite code copied to clipboard.");
                                        })
                                    />
                                    <Show when=move || copied_inline.get()>
                                        <p class="mt-1.5 text-xs text-emerald-700">"✓ Copied to clipboard!"</p>
                                    </Show>
                                </div>
                            })}
                            <DialogFooter class="mt-2">
                                <Button attr:r#type="button" on:click=move |_| code_modal_client.set(None)>"Done"</Button>
                            </DialogFooter>
                        </div>
                    }
                }}
            </Modal>

            // View Team Members Modal
            <Modal
                open=Signal::derive(move || members_modal_client.get().is_some())
                on_close=Callback::new(move |()| members_modal_client.set(None))
                max_width="max-w-xl"
            >
                {move || members_modal_client.get().map(|c| view! {
                    <div class="space-y-4">
                        <div>
                            <DialogTitle>"Team Members"</DialogTitle>
                            <DialogDescription class="text-sm">"View all team members associated with this client."</DialogDescription>
                        </div>
                        <TableWrapper class="rounded-md border-border">
                            <Table>
                                <TableHeader>
                                    <TableRow class="border-t-0 hover:bg-transparent">
                                        <TableHead>"MEMBER"</TableHead>
                                        <TableHead>"EMAIL"</TableHead>
                                        <TableHead>"PHONE NUMBER"</TableHead>
                                    </TableRow>
                                </TableHeader>
                                <TableBody>
                                    {if c.members.is_empty() {
                                        view! {
                                            <TableRow class="hover:bg-transparent">
                                                <TableCell attr:colspan="3" class="py-6 text-center text-muted-foreground">"No team members found."</TableCell>
                                            </TableRow>
                                        }.into_any()
                                    } else {
                                        c.members.into_iter().map(|m| view! {
                                            <TableRow>
                                                <TableCell class="py-2.5 font-medium text-foreground">{format!("{} {}", m.first_name, m.last_name)}</TableCell>
                                                <TableCell class="py-2.5 text-muted-foreground">{m.email}</TableCell>
                                                <TableCell class="py-2.5 text-muted-foreground">{m.phone.unwrap_or_else(|| "—".to_string())}</TableCell>
                                            </TableRow>
                                        }).collect_view().into_any()
                                    }}
                                </TableBody>
                            </Table>
                        </TableWrapper>
                        <DialogFooter class="mt-2">
                            <Button variant=ButtonVariant::Outline attr:r#type="button" on:click=move |_| members_modal_client.set(None)>"Close"</Button>
                        </DialogFooter>
                    </div>
                })}
            </Modal>
        </AppShell>
    }
}
