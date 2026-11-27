use crate::api::{
    add_project_member_fn, create_project_fn, delete_project_fn, list_clients_fn,
    list_project_members_fn, list_projects_fn, remove_project_member_fn, search_staff_profiles_fn,
    update_project_fn,
};
use crate::shell::{AppShell, use_auth};
use crate::ui::{
    Alert, AlertVariant, Badge, BadgeSize, BadgeVariant, Button, ButtonSize, ButtonVariant, Card,
    ConfirmPhraseModal, ConfirmationModal, DialogDescription, DialogFooter, DialogHeader,
    DialogTitle, Divider, Empty, EmptyDescription, FormField, Input, LackingStatus, Modal,
    PageHeader, PageSubtitle, PageTitle, SearchingStatus, SelectNative, Skeleton, Table, TableBody,
    TableCell, TableHead, TableHeader, TableRow, TableWrapper, Textarea, format_date_short,
    from_datetime_local_input, to_datetime_local_input, use_toast,
};
use domain::{
    PROJECT_OWNER_ROLE, PROJECT_TEAM_ROLE, ProjectCardDto, ProjectCreateInput, ProjectMemberDto,
    ProjectStatus, ProjectUpdateInput, TeamMemberDto, department_badge_class,
    field_validation_errors,
};
use garde::Validate;
use icondata as i;
use leptos::prelude::*;
use leptos_icons::Icon;
use leptos_router::components::A;
use leptos_use_fn_debounce_throttle::use_debounce_fn;
use leptos_use_on_click_outside::on_click_outside;
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

#[component]
pub fn ProjectsPage() -> impl IntoView {
    let auth = use_auth();
    let toast = use_toast();

    let reload = RwSignal::new(0u32);
    let projects_res = Resource::new(
        move || reload.get(),
        |_| async move { list_projects_fn().await },
    );
    let clients_res = Resource::new(
        move || auth.profile.get().is_some_and(|p| !p.is_client()),
        |is_staff| async move {
            if is_staff {
                list_clients_fn().await.unwrap_or_default()
            } else {
                vec![]
            }
        },
    );

    let expanded = RwSignal::new(HashSet::from([
        ProjectStatus::Active,
        ProjectStatus::Pending,
        ProjectStatus::Completed,
    ]));
    let toggle_section = move |status: ProjectStatus| {
        expanded.update(|set| {
            if !set.remove(&status) {
                set.insert(status);
            }
        });
    };

    // Modals & form state
    let form_open = RwSignal::new(false);
    let editing_project = RwSignal::new(None::<ProjectCardDto>);
    let discard_open = RwSignal::new(false);
    let delete_target = RwSignal::new(None::<ProjectCardDto>);
    let delete_busy = RwSignal::new(false);
    let members_project_id = RwSignal::new(None::<Uuid>);

    let f_name = RwSignal::new(String::new());
    let f_desc = RwSignal::new(String::new());
    let f_client_id = RwSignal::new(String::new());
    let f_start = RwSignal::new(String::new());
    let f_end = RwSignal::new(String::new());
    let f_dirty = RwSignal::new(false);
    let f_errors = RwSignal::new(HashMap::<String, String>::new());
    let f_submitting = RwSignal::new(false);

    let mark_dirty = Callback::new(move |_: String| f_dirty.set(true));
    let field_err =
        move |key: &'static str| Signal::derive(move || f_errors.get().get(key).cloned());
    let has_err = move |key: &'static str| Signal::derive(move || f_errors.get().contains_key(key));

    let open_create = move |_| {
        editing_project.set(None);
        for sig in [f_name, f_desc, f_client_id, f_start, f_end] {
            sig.set(String::new());
        }
        f_dirty.set(false);
        f_errors.set(HashMap::new());
        form_open.set(true);
    };

    let open_edit = Callback::new(move |p: ProjectCardDto| {
        f_name.set(p.name.clone());
        f_desc.set(p.description.clone().unwrap_or_default());
        f_client_id.set(p.client_id.map(|id| id.to_string()).unwrap_or_default());
        f_start.set(to_datetime_local_input(Some(p.plan_start_at)));
        f_end.set(to_datetime_local_input(Some(p.plan_end_at)));
        f_dirty.set(false);
        f_errors.set(HashMap::new());
        editing_project.set(Some(p));
        form_open.set(true);
    });

    let request_close_form = Callback::new(move |()| {
        if f_dirty.get_untracked() && !f_submitting.get_untracked() {
            discard_open.set(true);
        } else {
            form_open.set(false);
        }
    });

    let on_submit_project = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let mut errs = HashMap::new();
        let ps = from_datetime_local_input(&f_start.get_untracked());
        let pe = from_datetime_local_input(&f_end.get_untracked());
        if ps.is_none() {
            errs.insert("plan_start".into(), "Plan Start Date is required".into());
        }
        if pe.is_none() {
            errs.insert("plan_end".into(), "Plan End Date is required".into());
        }
        if let (Some(s), Some(e)) = (ps, pe)
            && s > e
        {
            errs.insert("plan_start".into(), "Start must be before End".into());
            errs.insert("plan_end".into(), "End must be after Start".into());
        }

        if let Some(ed) = editing_project.get_untracked() {
            if !errs.is_empty() {
                f_errors.set(errs);
                return;
            }
            let input = ProjectUpdateInput {
                project_id: ed.project_id,
                name: f_name.get_untracked(),
                description: f_desc.get_untracked(),
                client_id: None,
                plan_start: ps.unwrap(),
                plan_end: pe.unwrap(),
            };
            if let Err(rep) = input.validate() {
                f_errors.set(field_validation_errors(&rep));
                return;
            }
            f_errors.set(HashMap::new());
            f_submitting.set(true);
            let tid = toast.loading(
                "Saving Changes",
                "Please wait while your changes are being saved...",
            );
            leptos::task::spawn_local(async move {
                let res = update_project_fn(input).await;
                toast.dismiss(tid);
                match res {
                    Ok(()) => {
                        toast.success("Project Edited", "Project successfully edited");
                        form_open.set(false);
                        reload.update(|n| *n += 1);
                    }
                    Err(e) => toast.error("Save Failed", e.to_string()),
                }
                f_submitting.set(false);
            });
        } else {
            let cid = Uuid::parse_str(&f_client_id.get_untracked()).ok();
            if cid.is_none() {
                errs.insert("client_id".into(), "Selecting a client is required".into());
            }
            if !errs.is_empty() {
                f_errors.set(errs);
                return;
            }
            let input = ProjectCreateInput {
                name: f_name.get_untracked(),
                description: f_desc.get_untracked(),
                client_id: cid.unwrap(),
                plan_start: ps.unwrap(),
                plan_end: pe.unwrap(),
            };
            if let Err(rep) = input.validate() {
                f_errors.set(field_validation_errors(&rep));
                return;
            }
            f_errors.set(HashMap::new());
            f_submitting.set(true);
            let tid = toast.loading(
                "Creating Project",
                "Please wait while your project is being created...",
            );
            leptos::task::spawn_local(async move {
                let res = create_project_fn(input).await;
                toast.dismiss(tid);
                match res {
                    Ok(created) => {
                        toast.success("Project Added", "Project successfully added");
                        form_open.set(false);
                        reload.update(|n| *n += 1);
                        members_project_id.set(Some(created.project_id));
                    }
                    Err(e) => toast.error("Creation Failed", e.to_string()),
                }
                f_submitting.set(false);
            });
        }
    };

    let projects_owner_flag = RwSignal::new(false);
    Effect::new(move |_| {
        if let Some(Ok(list)) = projects_res.get() {
            projects_owner_flag.set(list.is_empty() || list.iter().any(|p| p.is_owner));
        }
    });

    let can_add_project = move || {
        let Some(prof) = auth.profile.get() else {
            return false;
        };
        if prof.is_client() {
            return false;
        }
        prof.department_name.as_deref() == Some(PROJECT_OWNER_ROLE) || projects_owner_flag.get()
    };

    let loading_skeletons = || {
        view! {
            <div class="grid grid-cols-1 gap-4 md:grid-cols-3">
                <Skeleton class="h-24" />
                <Skeleton class="h-24" />
                <Skeleton class="h-24" />
            </div>
        }
    };

    let render_section = move |status: ProjectStatus,
                               title: &'static str,
                               empty_msg: &'static str,
                               icon_data: icondata::Icon,
                               icon_color: &'static str,
                               badge_variant: BadgeVariant,
                               items: Vec<ProjectCardDto>| {
        let count = items.len();
        let items_stored = StoredValue::new(items);
        let is_open = move || expanded.get().contains(&status);
        view! {
            <section class="space-y-3">
                <button
                    type="button"
                    class="flex items-center gap-2.5 text-left cursor-pointer group"
                    on:click=move |_| toggle_section(status)
                >
                    <span class=icon_color.to_string()><Icon icon=icon_data width="18" height="18" /></span>
                    <h3 class="text-base font-semibold text-foreground">{title}</h3>
                    <Badge variant=badge_variant>{count}</Badge>
                    <span class="text-muted-foreground transition-transform">
                        {move || if is_open() {
                            view! { <Icon icon=i::LuChevronDown width="16" height="16" /> }.into_any()
                        } else {
                            view! { <Icon icon=i::LuChevronRight width="16" height="16" /> }.into_any()
                        }}
                    </span>
                </button>

                <Show when=is_open>
                    {if items_stored.with_value(|v| v.is_empty()) {
                        view! {
                            <Empty class="py-6 border-brand-100">
                                <EmptyDescription class="text-sm">{empty_msg}</EmptyDescription>
                            </Empty>
                        }.into_any()
                    } else {
                        view! {
                            <div class="grid grid-cols-1 gap-4 md:grid-cols-2 lg:grid-cols-3">
                                {items_stored.get_value().into_iter().map(|proj| view! {
                                    <ProjectCard
                                        project=proj
                                        on_edit=open_edit
                                        on_manage_members=Callback::new(move |id| members_project_id.set(Some(id)))
                                        on_delete=Callback::new(move |p| delete_target.set(Some(p)))
                                    />
                                }).collect_view()}
                            </div>
                        }.into_any()
                    }}
                </Show>
            </section>
        }
    };

    view! {
        <AppShell>
            <div class="space-y-8">
                <PageHeader class="items-end">
                    <div>
                        <PageTitle>"Projects"</PageTitle>
                        <PageSubtitle>"Manage and track the projects assigned to you."</PageSubtitle>
                    </div>
                    <Show when=can_add_project>
                        <Button attr:r#type="button" on:click=open_create>
                            <Icon icon=i::LuPlus width="16" height="16" />
                            <span>"Add Project"</span>
                        </Button>
                    </Show>
                </PageHeader>

                <Suspense fallback=loading_skeletons>
                    {move || match projects_res.get() {
                        None => loading_skeletons().into_any(),
                        Some(Err(_)) => view! {
                            <Alert variant=AlertVariant::Destructive>"Failed to load projects. Please try again."</Alert>
                        }.into_any(),
                        Some(Ok(list)) => {
                            let active: Vec<_> = list.iter().filter(|p| p.status == ProjectStatus::Active).cloned().collect();
                            let pending: Vec<_> = list.iter().filter(|p| p.status == ProjectStatus::Pending).cloned().collect();
                            let completed: Vec<_> = list.iter().filter(|p| p.status == ProjectStatus::Completed).cloned().collect();
                            view! {
                                <div class="space-y-8">
                                    {render_section(ProjectStatus::Active, "Active Projects", "No active projects.", i::LuLayers, "text-brand-500", BadgeVariant::Brand, active)}
                                    {render_section(ProjectStatus::Pending, "Pending Projects", "No pending projects.", i::LuCircleEllipsis, "text-red-600", BadgeVariant::Destructive, pending)}
                                    {render_section(ProjectStatus::Completed, "Completed Projects", "No completed projects yet.", i::LuCircleCheck, "text-green-600", BadgeVariant::Success, completed)}
                                </div>
                            }.into_any()
                        }
                    }}
                </Suspense>
            </div>

            // Create / Edit Project Modal
            <Modal open=Signal::derive(move || form_open.get()) on_close=request_close_form>
                {move || {
                    let is_edit = editing_project.get().is_some();
                    let clients = clients_res.get().unwrap_or_default();
                    view! {
                        <div>
                            <DialogTitle>{if is_edit { "Edit Project" } else { "Create New Project" }}</DialogTitle>
                            <DialogDescription class="text-sm">"Fill in the details for this project."</DialogDescription>
                            <form on:submit=on_submit_project class="mt-4 space-y-4" novalidate>
                                <FormField label="Project Name" required=true error=field_err("name")>
                                    <Input value=f_name placeholder="Project Name" has_error=has_err("name") on_input_cb=mark_dirty attr:maxlength="50" />
                                </FormField>
                                <FormField label="Description">
                                    <Textarea value=f_desc rows=4 placeholder="Project Description" on_input_cb=mark_dirty attr:maxlength="160" />
                                </FormField>
                                {(!is_edit).then(|| view! {
                                    <FormField label="Client" required=true error=field_err("client_id")>
                                        <SelectNative value=f_client_id has_error=has_err("client_id") on_change_cb=mark_dirty>
                                            <option value="">"Select client..."</option>
                                            {clients.into_iter().map(|c| view! { <option value=c.client_id.to_string()>{c.client_name}</option> }).collect_view()}
                                        </SelectNative>
                                    </FormField>
                                })}
                                <div class="grid grid-cols-1 sm:grid-cols-2 gap-4">
                                    <FormField label="Plan Start" required=true error=field_err("plan_start")>
                                        <Input value=f_start r#type="datetime-local" has_error=has_err("plan_start") on_input_cb=mark_dirty />
                                    </FormField>
                                    <FormField label="Plan End" required=true error=field_err("plan_end")>
                                        <Input value=f_end r#type="datetime-local" has_error=has_err("plan_end") on_input_cb=mark_dirty />
                                    </FormField>
                                </div>
                                <DialogFooter class="mt-0 pt-2">
                                    <Button variant=ButtonVariant::Ghost attr:r#type="button" on:click=move |_| request_close_form.run(())>"Cancel"</Button>
                                    <Button attr:r#type="submit" attr:disabled=move || f_submitting.get()>
                                        {move || if f_submitting.get() {
                                            if is_edit { "Saving…" } else { "Creating…" }
                                        } else if is_edit { "Save Changes" } else { "Create Project" }}
                                    </Button>
                                </DialogFooter>
                            </form>
                        </div>
                    }
                }}
            </Modal>

            <ConfirmationModal
                open=Signal::derive(move || discard_open.get())
                title="Discard Unsaved Changes?"
                description="You have unsaved information in this project. Are you sure you want to discard your changes?"
                cancel_label="Keep Editing"
                confirm_label="Discard Changes"
                destructive=true
                on_cancel=Callback::new(move |()| discard_open.set(false))
                on_confirm=Callback::new(move |()| { discard_open.set(false); form_open.set(false); })
            />

            <ConfirmPhraseModal
                open=Signal::derive(move || delete_target.get().is_some())
                title="Delete Project"
                description=Signal::derive(move || {
                    let name = delete_target.get().map(|p| p.name).unwrap_or_default();
                    format!("This action cannot be undone. Please type {name} to confirm.")
                })
                phrase=Signal::derive(move || delete_target.get().map(|p| p.name).unwrap_or_default())
                placeholder="Project Name"
                confirm_label="Delete Project"
                destructive=true
                busy=Signal::derive(move || delete_busy.get())
                on_cancel=Callback::new(move |()| delete_target.set(None))
                on_confirm=Callback::new(move |()| {
                    let Some(target) = delete_target.get_untracked() else { return; };
                    delete_busy.set(true);
                    leptos::task::spawn_local(async move {
                        match delete_project_fn(target.project_id, target.name).await {
                            Ok(()) => {
                                toast.delete("Project Deleted", "Project successfully deleted");
                                delete_target.set(None);
                                reload.update(|n| *n += 1);
                            }
                            Err(e) => toast.error("Delete Failed", e.to_string()),
                        }
                        delete_busy.set(false);
                    });
                })
            />

            <ManageMembersModal
                project_id=members_project_id
                on_close=Callback::new(move |()| members_project_id.set(None))
            />
        </AppShell>
    }
}

#[component]
fn ProjectCard(
    project: ProjectCardDto,
    on_edit: Callback<ProjectCardDto>,
    on_manage_members: Callback<Uuid>,
    on_delete: Callback<ProjectCardDto>,
) -> impl IntoView {
    let menu_open = RwSignal::new(false);
    let menu_ref = NodeRef::<leptos::html::Div>::new();
    let _ = on_click_outside(menu_ref, move |_| {
        menu_open.set(false);
    });
    let badge_variant = match project.status {
        ProjectStatus::Active => BadgeVariant::Brand,
        ProjectStatus::Pending => BadgeVariant::Destructive,
        ProjectStatus::Completed => BadgeVariant::Success,
    };
    let end_date = match project.status {
        ProjectStatus::Completed => project.actual_end_at.unwrap_or(project.plan_end_at),
        _ => project.plan_end_at,
    };
    let start_date = project.actual_start_at.unwrap_or(project.plan_start_at);
    let href = format!("/projects/{}", project.project_id);
    let aria_label = format!("Open project {}", project.name);
    let p_edit = StoredValue::new(project.clone());
    let p_del = StoredValue::new(project.clone());
    let pid = project.project_id;

    view! {
        <Card class="relative p-5 shadow-xs hover:border-brand-200 transition-colors">
            <div class="flex items-start justify-between gap-3">
                <A href=href attr:aria-label=aria_label attr:class="min-w-0 flex-1 block group">
                    <Badge variant=badge_variant size=BadgeSize::Sm class="uppercase tracking-wide">
                        {project.status.as_str()}
                    </Badge>
                    <h4 class="mt-2 text-base font-semibold text-foreground group-hover:text-brand-600 truncate">
                        {project.name.clone()}
                    </h4>
                    <p class="mt-1 text-xs text-muted-foreground">
                        {project.client_name.clone().unwrap_or_else(|| "—".to_string())}
                    </p>
                    <div class="mt-3 flex items-center gap-2 text-xs text-muted-foreground">
                        <Icon icon=i::LuCalendar width="13" height="13" />
                        <span>{format!("{} — {}", format_date_short(start_date), format_date_short(end_date))}</span>
                    </div>
                </A>

                {project.is_owner.then(|| view! {
                    <div class="relative" node_ref=menu_ref>
                        <Button
                            variant=ButtonVariant::Ghost size=ButtonSize::IconSm class="text-muted-foreground"
                            attr:r#type="button" attr:aria-label="Project options"
                            on:click=move |_| menu_open.update(|v| *v = !*v)
                        >
                            <Icon icon=i::LuEllipsisVertical width="16" height="16" />
                        </Button>
                        <Show when=move || menu_open.get()>
                            <div class="absolute right-0 mt-1 w-52 rounded-md border border-brand-100 bg-popover py-1 shadow-lg z-30">
                                <Button
                                    variant=ButtonVariant::Ghost size=ButtonSize::Sm
                                    class="w-full justify-start rounded-none px-3 font-normal" attr:r#type="button"
                                    on:click=move |_| { menu_open.set(false); on_edit.run(p_edit.get_value()); }
                                >
                                    <Icon icon=i::LuPencil width="13" height="13" /><span>"Edit project details"</span>
                                </Button>
                                <Button
                                    variant=ButtonVariant::Ghost size=ButtonSize::Sm
                                    class="w-full justify-start rounded-none px-3 font-normal" attr:r#type="button"
                                    on:click=move |_| { menu_open.set(false); on_manage_members.run(pid); }
                                >
                                    <Icon icon=i::LuUsers width="13" height="13" /><span>"Manage project members"</span>
                                </Button>
                                <Divider class="my-1" />
                                <Button
                                    variant=ButtonVariant::Ghost size=ButtonSize::Sm
                                    class="w-full justify-start rounded-none px-3 font-normal text-destructive hover:bg-red-50 hover:text-destructive"
                                    attr:r#type="button"
                                    on:click=move |_| { menu_open.set(false); on_delete.run(p_del.get_value()); }
                                >
                                    <Icon icon=i::LuTrash2 width="13" height="13" /><span>"Delete Project"</span>
                                </Button>
                            </div>
                        </Show>
                    </div>
                })}
            </div>
        </Card>
    }
}

#[component]
fn ManageMembersModal(project_id: RwSignal<Option<Uuid>>, on_close: Callback<()>) -> impl IntoView {
    let toast = use_toast();
    let reload_members = RwSignal::new(0u32);
    let members_res = Resource::new(
        move || (project_id.get(), reload_members.get()),
        |(pid, _)| async move {
            match pid {
                Some(id) => list_project_members_fn(id).await.unwrap_or_default(),
                None => vec![],
            }
        },
    );

    let search_input = RwSignal::new(String::new());
    let search_results = RwSignal::new(Vec::<TeamMemberDto>::new());
    let searching = RwSignal::new(false);

    let run_search = Callback::new({
        let debounced = use_debounce_fn(
            move || {
                let q = search_input.get_untracked();
                if q.trim().is_empty() {
                    search_results.set(vec![]);
                    searching.set(false);
                    return;
                }
                searching.set(true);
                leptos::task::spawn_local(async move {
                    search_results.set(search_staff_profiles_fn(q).await.unwrap_or_default());
                    searching.set(false);
                });
            },
            300.0,
        );
        move |()| debounced()
    });

    Effect::new(move |_| {
        if project_id.get().is_some() {
            search_input.set(String::new());
            search_results.set(vec![]);
        }
    });

    view! {
        <Modal open=Signal::derive(move || project_id.get().is_some()) on_close=on_close max_width="max-w-2xl">
            <div class="space-y-4">
                <DialogHeader class="mb-0">
                    <div>
                        <DialogTitle>"Manage Project Members"</DialogTitle>
                        <DialogDescription class="text-sm">"Find and remove members for this project."</DialogDescription>
                    </div>
                    <Button
                        variant=ButtonVariant::Ghost size=ButtonSize::IconSm class="text-muted-foreground"
                        attr:r#type="button" attr:aria-label="Close" on:click=move |_| on_close.run(())
                    >
                        <Icon icon=i::LuX width="18" height="18" />
                    </Button>
                </DialogHeader>

                <div class="relative">
                    <span class="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-muted-foreground">
                        <Icon icon=i::LuSearch width="15" height="15" />
                    </span>
                    <Input
                        id="member-search" r#type="search" value=search_input
                        placeholder="Search for people to add" class="pl-9"
                        on_input_cb=Callback::new(move |_| {
                            run_search.run(());
                        })
                    />
                </div>

                {move || {
                    if search_input.get().trim().is_empty() { return view! { <div></div> }.into_any(); }
                    if searching.get() { return view! { <SearchingStatus /> }.into_any(); }
                    let results = search_results.get();
                    if results.is_empty() { return view! { <LackingStatus /> }.into_any(); }
                    let current_ids: HashSet<Uuid> = members_res.get().unwrap_or_default().into_iter().map(|m| m.user_id).collect();

                    view! {
                        <div class="rounded-md border border-border divide-y divide-border max-h-48 overflow-y-auto">
                            {results.into_iter().map(|u| {
                                let already = current_ids.contains(&u.profile_id);
                                let (uid, first, full) = (u.profile_id, u.first_name.clone(), u.full_name());
                                let label = if already { "Already a member".to_string() } else { format!("Add {first}") };
                                view! {
                                    <div class="flex items-center justify-between px-3 py-2 text-sm">
                                        <div>
                                            <p class="font-medium text-foreground">{full}</p>
                                            <p class="text-xs text-muted-foreground">{u.email}</p>
                                        </div>
                                        <Button
                                            variant=ButtonVariant::Outline size=ButtonSize::Sm class="h-7 px-2.5"
                                            attr:r#type="button" attr:disabled=already attr:title=label.clone() attr:aria-label=label
                                            on:click=move |_| {
                                                let Some(pid) = project_id.get_untracked() else { return; };
                                                let fname = first.clone();
                                                leptos::task::spawn_local(async move {
                                                    match add_project_member_fn(pid, uid, PROJECT_TEAM_ROLE.to_string()).await {
                                                        Ok(()) => {
                                                            toast.success("Given access", format!("{fname} successfully added"));
                                                            reload_members.update(|n| *n += 1);
                                                        }
                                                        Err(e) => toast.error("Failed to add member", e.to_string()),
                                                    }
                                                });
                                            }
                                        >
                                            {if already {
                                                view! { <Icon icon=i::LuCheck width="14" height="14" /> }.into_any()
                                            } else {
                                                view! { <Icon icon=i::LuUserPlus width="14" height="14" /> }.into_any()
                                            }}
                                        </Button>
                                    </div>
                                }
                            }).collect_view()}
                        </div>
                    }.into_any()
                }}

                <TableWrapper class="border-border rounded-md">
                    <Table>
                        <TableHeader>
                            <tr>
                                <TableHead>"NAME"</TableHead>
                                <TableHead>"DEPARTMENT"</TableHead>
                                <TableHead class="text-right"><span class="sr-only">"Actions"</span></TableHead>
                            </tr>
                        </TableHeader>
                        <TableBody>
                            {move || {
                                let members: Vec<ProjectMemberDto> = members_res.get().unwrap_or_default();
                                let owner_count = members.iter().filter(|m| m.role_name == PROJECT_OWNER_ROLE).count();
                                if members.is_empty() {
                                    return view! {
                                        <TableRow class="hover:bg-transparent">
                                            <TableCell attr:colspan="3" class="py-6 text-center text-muted-foreground">"No members yet."</TableCell>
                                        </TableRow>
                                    }.into_any();
                                }
                                members.into_iter().map(|m| {
                                    let is_last_owner = m.role_name == PROJECT_OWNER_ROLE && owner_count <= 1;
                                    let dept = m.department_name.clone().unwrap_or_else(|| "—".to_string());
                                    let badge_cls = department_badge_class(&dept);
                                    let (uid, first, full) = (m.user_id, m.first_name.clone(), m.full_name());
                                    let display_name = if full.is_empty() { "Unknown User".to_string() } else { full.clone() };
                                    let remove_aria = format!("Remove {full}");
                                    let remove_title = if is_last_owner {
                                        "Cannot remove the last Project Owner".to_string()
                                    } else {
                                        format!("Remove {first}")
                                    };
                                    view! {
                                        <TableRow class="hover:bg-transparent">
                                            <TableCell class="py-2.5">
                                                <p class="font-medium text-foreground">{display_name}</p>
                                                <p class="text-xs text-muted-foreground">{if m.email.is_empty() { "No email".to_string() } else { m.email }}</p>
                                            </TableCell>
                                            <TableCell class="py-2.5">
                                                <Badge variant=BadgeVariant::Muted class=format!("font-medium {badge_cls}")>{dept}</Badge>
                                            </TableCell>
                                            <TableCell class="py-2.5 text-right">
                                                <Button
                                                    variant=ButtonVariant::Ghost size=ButtonSize::IconSm
                                                    class="text-muted-foreground hover:bg-red-50 hover:text-destructive"
                                                    attr:r#type="button" attr:disabled=is_last_owner
                                                    attr:title=remove_title
                                                    attr:aria-label=remove_aria
                                                    on:click=move |_| {
                                                        let Some(pid) = project_id.get_untracked() else { return; };
                                                        let fname = first.clone();
                                                        leptos::task::spawn_local(async move {
                                                            match remove_project_member_fn(pid, uid).await {
                                                                Ok(()) => {
                                                                    toast.success("Removed Access", format!("{fname} successfully removed"));
                                                                    reload_members.update(|n| *n += 1);
                                                                }
                                                                Err(e) => toast.error("Failed to remove member", e.to_string()),
                                                            }
                                                        });
                                                    }
                                                >
                                                    <Icon icon=i::LuTrash2 width="15" height="15" />
                                                </Button>
                                            </TableCell>
                                        </TableRow>
                                    }
                                }).collect_view().into_any()
                            }}
                        </TableBody>
                    </Table>
                </TableWrapper>

                <DialogFooter class="mt-0">
                    <Button variant=ButtonVariant::Outline attr:r#type="button" on:click=move |_| on_close.run(())>"Close"</Button>
                </DialogFooter>
            </div>
        </Modal>
    }
}
