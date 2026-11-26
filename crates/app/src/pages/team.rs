use crate::api::{generate_staff_invite_code_fn, get_dashboard_role_fn, list_team_profiles_fn};
use crate::shell::AppShell;
use crate::ui::{
    Badge, BadgeVariant, Button, ButtonSize, ButtonVariant, DialogDescription, DialogFooter,
    DialogTitle, Empty, EmptyTitle, FormField, Input, Label, Modal, PageHeader, PageSubtitle,
    PageTitle, SelectNative, Table, TableBody, TableCell, TableHead, TableHeader, TableRow,
    TableWrapper, use_toast,
};
use domain::{DashboardRole, TeamMemberDto, department_badge_class, get_initials};
use icondata as i;
use leptos::prelude::*;
use leptos_icons::Icon;
use leptos_use_clipboard::use_clipboard;

#[derive(Clone, Copy, PartialEq, Eq)]
enum TeamSortCol {
    Name,
    Email,
    Contact,
    JobTitle,
    Department,
}

#[component]
pub fn TeamPage() -> impl IntoView {
    let toast = use_toast();
    let clipboard = use_clipboard();
    let copy_text = Callback::new(move |text: String| (clipboard.copy)(&text));

    let team_res = Resource::new(|| (), |_| async move { list_team_profiles_fn().await });
    let role_res = Resource::new(|| (), |_| async move { get_dashboard_role_fn().await });

    let is_owner_sig = RwSignal::new(false);
    Effect::new(move |_| {
        if let Some(Ok(role)) = role_res.get() {
            is_owner_sig.set(role == DashboardRole::Owner);
        }
    });
    let is_owner = move || is_owner_sig.get();

    let search = RwSignal::new(String::new());
    let sort_col = RwSignal::new(TeamSortCol::Name);
    let sort_asc = RwSignal::new(true);

    // Generate Staff Code Modal
    let modal_open = RwSignal::new(false);
    let target_dept = RwSignal::new("Project Team".to_string());
    let generating = RwSignal::new(false);
    let generated_code = RwSignal::new(None::<(String, String)>);

    let toggle_sort = move |col: TeamSortCol| {
        if sort_col.get_untracked() == col {
            sort_asc.update(|a| *a = !*a);
        } else {
            sort_col.set(col);
            sort_asc.set(true);
        }
    };

    let on_generate = move |_| {
        let dept = target_dept.get_untracked();
        generating.set(true);
        leptos::task::spawn_local(async move {
            match generate_staff_invite_code_fn(dept.clone()).await {
                Ok(res) => {
                    toast.success(
                        "Invite Code Generated",
                        format!("Code for {} created successfully.", res.department),
                    );
                    generated_code.set(Some((res.department, res.invite_code)));
                }
                Err(e) => toast.error("Generation Failed", e.to_string()),
            }
            generating.set(false);
        });
    };

    view! {
        <AppShell>
            <div class="space-y-6">
                <PageHeader>
                    <div>
                        <PageTitle>"Acesoft Team"</PageTitle>
                        <PageSubtitle>"View your fellow Acesoft Team members."</PageSubtitle>
                    </div>
                </PageHeader>

                <div class="flex flex-wrap items-center justify-between gap-3">
                    <div class="relative w-full max-w-sm">
                        <span class="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-muted-foreground">
                            <Icon icon=i::LuSearch width="16" height="16" />
                        </span>
                        <Input value=search r#type="search" placeholder="Search by name, email, or department..." class="pl-9 pr-3" />
                    </div>
                    <Show when=is_owner>
                        <Button
                            attr:r#type="button"
                            on:click=move |_| {
                                generated_code.set(None);
                                target_dept.set("Project Team".to_string());
                                modal_open.set(true);
                            }
                        >
                            <Icon icon=i::LuKey width="15" height="15" />
                            <span>"Generate Code"</span>
                        </Button>
                    </Show>
                </div>

                <TableWrapper>
                    <Table>
                        <TableHeader>
                            <TableRow class="border-t-0 hover:bg-transparent">
                                <TableHead class="py-3 cursor-pointer" on:click=move |_| toggle_sort(TeamSortCol::Name)>"NAME"</TableHead>
                                <TableHead class="py-3 cursor-pointer" on:click=move |_| toggle_sort(TeamSortCol::Email)>"EMAIL"</TableHead>
                                <TableHead class="py-3 cursor-pointer" on:click=move |_| toggle_sort(TeamSortCol::Contact)>"CONTACT"</TableHead>
                                <TableHead class="py-3 cursor-pointer" on:click=move |_| toggle_sort(TeamSortCol::JobTitle)>"JOB TITLE"</TableHead>
                                <TableHead class="py-3 cursor-pointer" on:click=move |_| toggle_sort(TeamSortCol::Department)>"DEPARTMENT"</TableHead>
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            <Suspense fallback=|| view! {
                                <TableRow class="hover:bg-transparent"><TableCell attr:colspan="5" class="py-8 text-center text-muted-foreground">"Loading..."</TableCell></TableRow>
                            }>
                                {move || match team_res.get() {
                                    None => view! {
                                        <TableRow class="hover:bg-transparent"><TableCell attr:colspan="5" class="py-8 text-center text-muted-foreground">"Loading..."</TableCell></TableRow>
                                    }.into_any(),
                                    Some(Err(e)) => view! {
                                        <TableRow class="hover:bg-transparent"><TableCell attr:colspan="5" class="py-8 text-center text-destructive">{e.to_string()}</TableCell></TableRow>
                                    }.into_any(),
                                    Some(Ok(list)) => {
                                        let q = search.get().trim().to_lowercase();
                                        let mut filtered: Vec<TeamMemberDto> = list
                                            .into_iter()
                                            .filter(|m| {
                                                q.is_empty()
                                                    || m.full_name().to_lowercase().contains(&q)
                                                    || m.email.to_lowercase().contains(&q)
                                                    || m.department_name.as_deref().unwrap_or("").to_lowercase().contains(&q)
                                                    || m.job_title.as_deref().unwrap_or("").to_lowercase().contains(&q)
                                            })
                                            .collect();
                                        let col = sort_col.get();
                                        let asc = sort_asc.get();
                                        filtered.sort_by(|a, b| {
                                            let ord = match col {
                                                TeamSortCol::Name => a.full_name().to_lowercase().cmp(&b.full_name().to_lowercase()),
                                                TeamSortCol::Email => a.email.cmp(&b.email),
                                                TeamSortCol::Contact => a.phone.cmp(&b.phone),
                                                TeamSortCol::JobTitle => a.job_title.cmp(&b.job_title),
                                                TeamSortCol::Department => a.department_name.cmp(&b.department_name),
                                            };
                                            if asc { ord } else { ord.reverse() }
                                        });
                                        if filtered.is_empty() {
                                            return view! {
                                                <TableRow class="hover:bg-transparent">
                                                    <TableCell attr:colspan="5" class="py-6">
                                                        <Empty class="border-0 bg-transparent py-2">
                                                            <EmptyTitle class="font-normal text-muted-foreground">"No team members found."</EmptyTitle>
                                                        </Empty>
                                                    </TableCell>
                                                </TableRow>
                                            }.into_any();
                                        }
                                        filtered.into_iter().map(|m| {
                                            let full = m.full_name();
                                            let dept = m.department_name.clone().unwrap_or_else(|| "—".to_string());
                                            let badge_cls = department_badge_class(&dept);
                                            view! {
                                                <TableRow>
                                                    <TableCell>
                                                        <div class="flex items-center gap-3">
                                                            <span class="flex h-8 w-8 shrink-0 items-center justify-center rounded-full bg-brand-600 text-xs font-semibold text-white">
                                                                {get_initials(&full)}
                                                            </span>
                                                            <span class="font-medium text-foreground">{full}</span>
                                                        </div>
                                                    </TableCell>
                                                    <TableCell class="text-muted-foreground">{m.email}</TableCell>
                                                    <TableCell class="text-muted-foreground">{m.phone.unwrap_or_else(|| "—".to_string())}</TableCell>
                                                    <TableCell class="text-muted-foreground">{m.job_title.unwrap_or_else(|| "—".to_string())}</TableCell>
                                                    <TableCell>
                                                        <Badge variant=BadgeVariant::Muted class=format!("font-medium {badge_cls}")>{dept}</Badge>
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

            <Modal
                open=Signal::derive(move || modal_open.get())
                on_close=Callback::new(move |()| modal_open.set(false))
                max_width="max-w-md"
            >
                {move || match generated_code.get() {
                    Some((dept, code)) => {
                        let code_copy = StoredValue::new(code.clone());
                        view! {
                            <div class="space-y-4">
                                <DialogTitle>"Generate Invite Code"</DialogTitle>
                                <DialogDescription class="text-sm">
                                    "This invite code is shown ONCE. Share it with the new team member to let them register."
                                </DialogDescription>
                                <div>
                                    <Label class="text-muted-foreground">{format!("{dept} Invite Code")}</Label>
                                    <div class="flex items-center gap-2">
                                        <code class="flex-1 rounded-md border border-brand-200 bg-brand-10 px-3 py-2.5 text-center font-mono text-base font-semibold tracking-widest text-brand-600">
                                            {code}
                                        </code>
                                        <Button
                                            variant=ButtonVariant::Outline
                                            size=ButtonSize::Icon
                                            attr:r#type="button"
                                            attr:aria-label="Copy invite code"
                                            on:click=move |_| {
                                                copy_text.run(code_copy.get_value());
                                                toast.success("Copied to Clipboard", "Invite code copied to your clipboard.");
                                            }
                                        >
                                            <Icon icon=i::LuCopy width="16" height="16" />
                                        </Button>
                                    </div>
                                </div>
                                <DialogFooter class="mt-2">
                                    <Button attr:r#type="button" on:click=move |_| modal_open.set(false)>"Done"</Button>
                                </DialogFooter>
                            </div>
                        }.into_any()
                    }
                    None => view! {
                        <div class="space-y-4">
                            <div>
                                <DialogTitle>"Generate Invite Code"</DialogTitle>
                                <DialogDescription class="text-sm">"Choose the department role for this invite code."</DialogDescription>
                            </div>
                            <FormField label="Target Department">
                                <SelectNative value=target_dept>
                                    <option value="Project Team">"Project Team"</option>
                                    <option value="Project Owner">"Project Owner"</option>
                                </SelectNative>
                            </FormField>
                            <DialogFooter class="mt-2">
                                <Button variant=ButtonVariant::Outline attr:r#type="button" on:click=move |_| modal_open.set(false)>"Cancel"</Button>
                                <Button attr:r#type="button" attr:disabled=move || generating.get() on:click=on_generate>
                                    {move || if generating.get() { "Generating…" } else { "Generate Code" }}
                                </Button>
                            </DialogFooter>
                        </div>
                    }.into_any(),
                }}
            </Modal>
        </AppShell>
    }
}
