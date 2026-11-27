use crate::api::{create_stage_fn, delete_stage_fn, get_project_structure_fn, update_stage_fn};
use crate::shell::{AppShell, BreadcrumbItem, use_auth, use_breadcrumbs};
use crate::ui::{
    Alert, AlertVariant, BackLink, Badge, BadgeSize, BadgeVariant, Button, ButtonSize,
    ButtonVariant, Card, CardDescription, CardTitle, ConfirmationModal, DialogDescription,
    DialogFooter, DialogTitle, Empty, EmptyDescription, EmptyTitle, FormField, Input, Modal,
    PageHeader, PageSubtitle, PageTitle, Progress, Skeleton, Textarea, format_date_short,
    from_datetime_local_input, to_datetime_local_input, use_toast,
};
use domain::{StageCreateInput, StageSummaryDto, StageUpdateInput, field_validation_errors};
use garde::Validate;
use icondata as i;
use leptos::prelude::*;
use leptos_icons::Icon;
use leptos_router::components::A;
use leptos_router::hooks::{use_navigate, use_params_map};
use std::collections::HashMap;
use uuid::Uuid;

const QUICK_LINK_CLS: &str = "flex items-center gap-2 rounded-md border border-border px-2.5 py-2 text-xs font-medium text-foreground hover:bg-brand-50 hover:text-brand-600 transition-colors";

fn structure_skeleton() -> impl IntoView {
    view! {
        <div class="space-y-6 py-4">
            <Skeleton class="h-9 w-64" />
            <div class="grid grid-cols-1 gap-4 lg:grid-cols-9">
                <Skeleton class="lg:col-span-3 h-32 w-full" />
                <Skeleton class="lg:col-span-3 h-32 w-full" />
                <Skeleton class="lg:col-span-3 h-32 w-full" />
            </div>
            <Skeleton class="h-44 w-full" />
        </div>
    }
}

#[component]
pub fn ProjectStructurePage() -> impl IntoView {
    let auth = use_auth();
    let toast = use_toast();
    let bc = use_breadcrumbs();
    let navigate = use_navigate();
    let params = use_params_map();

    let project_id = Memo::new(move |_| {
        params
            .get()
            .get("projectId")
            .and_then(|s| Uuid::parse_str(&s).ok())
    });

    let reload = RwSignal::new(0u32);
    let structure_res = Resource::new(
        move || (project_id.get(), reload.get()),
        |(pid, _)| async move {
            match pid {
                Some(id) => get_project_structure_fn(id).await,
                None => Err(ServerFnError::new("Invalid project ID")),
            }
        },
    );

    Effect::new(move |_| {
        if let Some(Ok(data)) = structure_res.get() {
            bc.set(vec![
                BreadcrumbItem {
                    label: "Projects".to_string(),
                    href: Some("/projects".to_string()),
                },
                BreadcrumbItem {
                    label: data.project.name.clone(),
                    href: None,
                },
            ]);
        }
    });

    let is_client = move || auth.profile.get().is_some_and(|p| p.is_client());
    let selected_stage_id = RwSignal::new(None::<Uuid>);

    // Stage Modal state
    let stage_modal_open = RwSignal::new(false);
    let editing_stage = RwSignal::new(None::<StageSummaryDto>);
    let discard_open = RwSignal::new(false);
    let delete_stage_target = RwSignal::new(None::<StageSummaryDto>);
    let delete_busy = RwSignal::new(false);

    let f_name = RwSignal::new(String::new());
    let f_desc = RwSignal::new(String::new());
    let f_start = RwSignal::new(String::new());
    let f_end = RwSignal::new(String::new());
    let f_dirty = RwSignal::new(false);
    let f_errors = RwSignal::new(HashMap::<String, String>::new());
    let f_submitting = RwSignal::new(false);
    let mark_dirty = Callback::new(move |_: String| f_dirty.set(true));

    let open_add_stage = move |_| {
        editing_stage.set(None);
        f_name.set(String::new());
        f_desc.set(String::new());
        f_start.set(String::new());
        f_end.set(String::new());
        f_dirty.set(false);
        f_errors.set(HashMap::new());
        stage_modal_open.set(true);
    };

    let open_edit_stage = move |st: StageSummaryDto| {
        f_name.set(st.name.clone());
        f_desc.set(st.description.clone().unwrap_or_default());
        f_start.set(to_datetime_local_input(Some(st.plan_start_at)));
        f_end.set(to_datetime_local_input(Some(st.plan_end_at)));
        f_dirty.set(false);
        f_errors.set(HashMap::new());
        editing_stage.set(Some(st));
        stage_modal_open.set(true);
    };

    let request_close_stage = Callback::new(move |()| {
        if f_dirty.get_untracked() && !f_submitting.get_untracked() {
            discard_open.set(true);
        } else {
            stage_modal_open.set(false);
        }
    });

    let on_submit_stage = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let mut errs = HashMap::new();
        let ps = from_datetime_local_input(&f_start.get_untracked());
        let pe = from_datetime_local_input(&f_end.get_untracked());
        if ps.is_none() {
            errs.insert(
                "plan_start".to_string(),
                "Plan Start Date is required".to_string(),
            );
        }
        if pe.is_none() {
            errs.insert(
                "plan_end".to_string(),
                "Plan End Date is required".to_string(),
            );
        }
        if let (Some(s), Some(e)) = (ps, pe)
            && s > e
        {
            errs.insert(
                "plan_start".to_string(),
                "Start must be before End".to_string(),
            );
            errs.insert(
                "plan_end".to_string(),
                "End must be after Start".to_string(),
            );
        }
        if !errs.is_empty() {
            f_errors.set(errs);
            return;
        }

        if let Some(ed) = editing_stage.get_untracked() {
            let input = StageUpdateInput {
                stage_id: ed.stage_id,
                name: f_name.get_untracked(),
                description: f_desc.get_untracked(),
                plan_start: ps.unwrap(),
                plan_end: pe.unwrap(),
            };
            if let Err(rep) = input.validate() {
                f_errors.set(field_validation_errors(&rep));
                return;
            }
            f_errors.set(HashMap::new());
            f_submitting.set(true);
            let sname = input.name.clone();
            leptos::task::spawn_local(async move {
                match update_stage_fn(input).await {
                    Ok(()) => {
                        toast.success(
                            "Stage Edited",
                            format!("\"{sname}\" has been updated successfully."),
                        );
                        stage_modal_open.set(false);
                        reload.update(|n| *n += 1);
                    }
                    Err(e) => toast.error("Edit Failed", e.to_string()),
                }
                f_submitting.set(false);
            });
        } else {
            let Some(pid) = project_id.get_untracked() else {
                return;
            };
            let input = StageCreateInput {
                project_id: pid,
                name: f_name.get_untracked(),
                description: f_desc.get_untracked(),
                plan_start: ps.unwrap(),
                plan_end: pe.unwrap(),
            };
            if let Err(rep) = input.validate() {
                f_errors.set(field_validation_errors(&rep));
                return;
            }
            f_errors.set(HashMap::new());
            f_submitting.set(true);
            let sname = input.name.clone();
            let tid = toast.loading(
                "Creating Stage",
                "Please wait while your stage is being created...",
            );
            leptos::task::spawn_local(async move {
                let res = create_stage_fn(input).await;
                toast.dismiss(tid);
                match res {
                    Ok(_) => {
                        toast.success(
                            "Stage Created",
                            format!("\"{sname}\" has been created successfully."),
                        );
                        stage_modal_open.set(false);
                        reload.update(|n| *n += 1);
                    }
                    Err(e) => toast.error("Creation Failed", e.to_string()),
                }
                f_submitting.set(false);
            });
        }
    };

    view! {
        <AppShell>
            <BackLink href="/projects" />
            <Suspense fallback=structure_skeleton>
                {move || match structure_res.get() {
                    None => structure_skeleton().into_any(),
                    Some(Err(e)) => view! { <Alert variant=AlertVariant::Destructive>{e.to_string()}</Alert> }.into_any(),
                    Some(Ok(data)) => {
                        let pid = data.project.project_id;
                        let stages = data.stages.clone();
                        let total_stages = stages.len();
                        let approved_stages = stages.iter().filter(|s| s.approved).count();
                        let overall_progress = if total_stages > 0 {
                            ((approved_stages as f64 / total_stages as f64) * 100.0).round() as usize
                        } else {
                            0
                        };

                        let actual_start = data
                            .project
                            .actual_start_at
                            .or_else(|| stages.iter().filter_map(|s| s.actual_start_at).min());
                        let planned_end = Some(data.project.plan_end_at);

                        let first_unapproved_idx = stages.iter().position(|s| !s.approved);
                        let last_approved_idx = stages.iter().rposition(|s| s.approved);
                        let progress_pct = if total_stages > 1 {
                            last_approved_idx
                                .map(|i| (i as f64 / (total_stages - 1) as f64) * 100.0)
                                .unwrap_or(0.0)
                        } else {
                            0.0
                        };

                        let active_stage = selected_stage_id
                            .get()
                            .and_then(|id| stages.iter().find(|s| s.stage_id == id).cloned())
                            .or_else(|| first_unapproved_idx.and_then(|idx| stages.get(idx).cloned()))
                            .or_else(|| stages.last().cloned());
                        let active_id = active_stage.as_ref().map(|s| s.stage_id);

                        let quick_links = [
                            ("contract", i::LuFileText, "View Contract"),
                            ("variables", i::LuKey, "Project Variables"),
                            ("issues", i::LuBug, "Issue Reporting"),
                            ("dashboard-analytics", i::LuChartGantt, "Gantt Chart"),
                        ];
                        let stat_cards = match &active_stage {
                            Some(s) => [
                                ("Phases Done", s.phases.done, s.phases.total),
                                ("Modules Done", s.modules.done, s.modules.total),
                                ("Workflows Done", s.workflows.done, s.workflows.total),
                                ("Tickets Done", s.tickets.done, s.tickets.total),
                            ],
                            None => [
                                ("Phases Done", 0, 0),
                                ("Modules Done", 0, 0),
                                ("Workflows Done", 0, 0),
                                ("Tickets Done", 0, 0),
                            ],
                        };
                        let nav_expiring = navigate.clone();

                        view! {
                            <div class="space-y-8">
                                <PageHeader>
                                    <div>
                                        <PageTitle>{data.project.name.clone()}</PageTitle>
                                        <PageSubtitle>
                                            {data.project.description.clone().unwrap_or_else(|| "Project structure & stage roadmap view".to_string())}
                                        </PageSubtitle>
                                    </div>
                                </PageHeader>

                                // Top 9-col grid: Project Dates, Overall Progress, Quick Access
                                <div class="grid grid-cols-1 gap-4 lg:grid-cols-9">
                                    <Card class="lg:col-span-3 p-5">
                                        <div class="flex items-center gap-2 text-xs font-semibold uppercase tracking-wider text-muted-foreground">
                                            <Icon icon=i::LuClock width="14" height="14" />
                                            <span>"Project Dates"</span>
                                        </div>
                                        <div class="mt-4 grid grid-cols-2 gap-4">
                                            <div>
                                                <p class="text-xs text-muted-foreground">"Actual Start"</p>
                                                <p class="mt-1 text-sm font-semibold text-foreground">
                                                    {actual_start.map(format_date_short).unwrap_or_else(|| "Not started".to_string())}
                                                </p>
                                            </div>
                                            <div>
                                                <p class="text-xs text-muted-foreground">"Planned End"</p>
                                                <p class="mt-1 text-sm font-semibold text-foreground">
                                                    {planned_end.map(format_date_short).unwrap_or_else(|| "Not set".to_string())}
                                                </p>
                                            </div>
                                        </div>
                                    </Card>

                                    <Card class="lg:col-span-3 p-5">
                                        <div class="flex items-center gap-2 text-xs font-semibold uppercase tracking-wider text-muted-foreground">
                                            <Icon icon=i::LuChartBar width="14" height="14" />
                                            <span>"Overall Progress"</span>
                                        </div>
                                        <div class="mt-4 flex items-baseline justify-between">
                                            <span class="text-xs text-muted-foreground">"Completion"</span>
                                            <span class="text-lg font-semibold text-foreground">{format!("{overall_progress}%")}</span>
                                        </div>
                                        <Progress value=Signal::derive(move || overall_progress as f64) class="mt-2 h-2.5" indicator_class="bg-green-600" />
                                    </Card>

                                    <Card class="lg:col-span-3 p-5">
                                        <p class="text-xs font-semibold uppercase tracking-wider text-muted-foreground mb-3">"Quick Access"</p>
                                        <div class="grid grid-cols-2 gap-2">
                                            {quick_links.into_iter().map(|(slug, icon, label)| view! {
                                                <A href=format!("/projects/{pid}/{slug}") attr:class=QUICK_LINK_CLS>
                                                    <Icon icon=icon width="14" height="14" />
                                                    <span>{label}</span>
                                                </A>
                                            }).collect_view()}
                                        </div>
                                    </Card>
                                </div>

                                // Stage Sequence horizontal stepper
                                <Card class="p-6">
                                    <div class="flex items-center justify-between mb-6">
                                        <span class="section-title">"Stage Sequence"</span>
                                        <Show when=move || !is_client()>
                                            <Button size=ButtonSize::Sm attr:r#type="button" on:click=open_add_stage>
                                                <Icon icon=i::LuPlus width="14" height="14" />
                                                <span>"New Stage"</span>
                                            </Button>
                                        </Show>
                                    </div>

                                    {if stages.is_empty() {
                                        view! {
                                            <Empty class="border-0 bg-transparent">
                                                <EmptyTitle>"No stages in sequence"</EmptyTitle>
                                                <EmptyDescription>
                                                    {if !is_client() {
                                                        "Create your first stage to establish the project roadmap and milestone sequence."
                                                    } else {
                                                        "No stages have been defined for this project roadmap yet."
                                                    }}
                                                </EmptyDescription>
                                            </Empty>
                                        }.into_any()
                                    } else {
                                        view! {
                                            <div class="relative overflow-x-auto pt-3 pb-2 px-2 hide-scrollbar">
                                                <div class="relative inline-flex items-start w-fit">
                                                    {(total_stages > 1).then(|| view! {
                                                        <div class="absolute h-0.5 bg-warm-gray-200" style="top: 26px; left: 65px; right: 65px;">
                                                            <div class="h-full bg-brand-600 transition-all" style=format!("width: {progress_pct:.1}%;")></div>
                                                        </div>
                                                    })}
                                                    {stages.iter().enumerate().map(|(idx, st)| {
                                                        let st_click = st.stage_id;
                                                        let st_edit = StoredValue::new(st.clone());
                                                        let st_edit_label = StoredValue::new(format!("Edit stage {}", st.name));
                                                        let is_selected = active_id == Some(st.stage_id);
                                                        let is_current = first_unapproved_idx == Some(idx);
                                                        let num_str = st.number.map(|n| n.to_string()).unwrap_or_else(|| (idx + 1).to_string());
                                                        let circle_cls = if st.approved {
                                                            "bg-brand-600 text-white border-brand-600"
                                                        } else if is_selected {
                                                            "bg-neutral-surface text-brand-600 border-brand-600 ring-4 ring-brand-100"
                                                        } else {
                                                            "bg-neutral-surface text-muted-foreground border-warm-gray-200"
                                                        };
                                                        view! {
                                                            <div
                                                                class="group relative flex flex-col items-center text-center shrink-0 cursor-pointer"
                                                                style="width: 130px;"
                                                                on:click=move |_| selected_stage_id.set(Some(st_click))
                                                            >
                                                                <div class=format!("relative z-10 flex h-13 w-13 items-center justify-center rounded-full border-2 text-sm font-semibold transition-all {circle_cls}")>
                                                                    {if st.approved {
                                                                        view! { <Icon icon=i::LuCheck width="18" height="18" /> }.into_any()
                                                                    } else {
                                                                        view! { <span>{num_str}</span> }.into_any()
                                                                    }}
                                                                    <Show when=move || !is_client()>
                                                                        <button
                                                                            type="button"
                                                                            title=st_edit_label.get_value()
                                                                            aria-label=st_edit_label.get_value()
                                                                            class="absolute -right-1 -top-1 hidden group-hover:flex h-6 w-6 items-center justify-center rounded-full border border-brand-100 bg-neutral-surface text-brand-600 shadow hover:bg-brand-50 cursor-pointer"
                                                                            on:click=move |ev| {
                                                                                ev.stop_propagation();
                                                                                open_edit_stage(st_edit.get_value());
                                                                            }
                                                                        >
                                                                            <Icon icon=i::LuPencil width="11" height="11" />
                                                                        </button>
                                                                    </Show>
                                                                </div>
                                                                <p class="mt-2.5 text-xs font-medium text-foreground px-1 truncate w-full">{st.name.clone()}</p>
                                                                {if st.approved {
                                                                    Some(view! { <Badge variant=BadgeVariant::Success size=BadgeSize::Sm class="mt-1">"Approved"</Badge> }.into_any())
                                                                } else if is_current {
                                                                    Some(view! { <Badge variant=BadgeVariant::Brand size=BadgeSize::Sm class="mt-1 border-brand-500/30">"In Progress"</Badge> }.into_any())
                                                                } else {
                                                                    None
                                                                }}
                                                            </div>
                                                        }
                                                    }).collect_view()}
                                                </div>
                                            </div>
                                        }.into_any()
                                    }}
                                </Card>

                                // Stage Details + Expiring Tickets
                                <div class="grid grid-cols-1 gap-6 lg:grid-cols-12">
                                    <Card class="lg:col-span-8 p-6 space-y-5">
                                        <div class="flex flex-wrap items-start justify-between gap-3">
                                            <div>
                                                <span class="section-title">"Stage Details"</span>
                                                <div class="mt-1 flex items-center gap-2">
                                                    <h3 class="text-xl font-semibold text-foreground">
                                                        {active_stage.as_ref().map(|s| s.name.clone()).unwrap_or_else(|| "No stage selected".to_string())}
                                                    </h3>
                                                    {active_stage.as_ref().filter(|s| s.approved).map(|_| view! {
                                                        <Badge variant=BadgeVariant::Success size=BadgeSize::Sm class="uppercase">"APPROVED"</Badge>
                                                    })}
                                                </div>
                                                <p class="mt-1 text-sm text-muted-foreground">
                                                    {match &active_stage {
                                                        None => "No stages have been created for this project yet. Add a stage to get started.".to_string(),
                                                        Some(s) => s.description.clone().unwrap_or_else(|| "No description provided for this stage.".to_string()),
                                                    }}
                                                </p>
                                            </div>
                                            {active_stage.as_ref().map(|s| {
                                                let ds = s.actual_start_at.unwrap_or(s.plan_start_at);
                                                let de = s.actual_end_at.unwrap_or(s.plan_end_at);
                                                view! {
                                                    <Badge variant=BadgeVariant::Muted class="rounded-md px-3 py-1.5 font-medium text-foreground">
                                                        {format!("{} — {}", format_date_short(ds), format_date_short(de))}
                                                    </Badge>
                                                }
                                            })}
                                        </div>

                                        <div class="grid grid-cols-2 sm:grid-cols-4 gap-3">
                                            {stat_cards.into_iter().map(|(label, done, total)| view! {
                                                <div class="rounded-md border border-border p-3">
                                                    <p class="text-xs text-muted-foreground">{label}</p>
                                                    <p class="mt-1 text-lg font-semibold text-foreground">{format!("{done} / {total}")}</p>
                                                </div>
                                            }).collect_view()}
                                        </div>

                                        {active_stage.as_ref().map(|s| {
                                            let sid = s.stage_id;
                                            view! {
                                                <div class="grid grid-cols-1 sm:grid-cols-2 gap-3 pt-1">
                                                    <A
                                                        href=format!("/projects/{pid}/stages/{sid}")
                                                        attr:class="flex items-center justify-between rounded-lg border border-brand-100 bg-brand-10 p-4 hover:bg-brand-50 transition-colors"
                                                    >
                                                        <div>
                                                            <p class="text-sm font-semibold text-brand-600">"Preview Stage"</p>
                                                            <p class="text-xs text-muted-foreground mt-0.5">"Explore full stage modules & workflow hierarchy"</p>
                                                        </div>
                                                        <span class="text-brand-600"><Icon icon=i::LuArrowRight width="16" height="16" /></span>
                                                    </A>
                                                    <A
                                                        href=format!("/projects/{pid}/stages/{sid}/gate")
                                                        attr:class="flex items-center justify-between rounded-lg border border-brand-100 bg-neutral-surface p-4 hover:bg-muted/40 transition-colors"
                                                    >
                                                        <div>
                                                            <p class="text-sm font-semibold text-foreground">"Preview Gate"</p>
                                                            <p class="text-xs text-muted-foreground mt-0.5">"Review mandatory compliance milestones"</p>
                                                        </div>
                                                        <span class="text-muted-foreground"><Icon icon=i::LuShieldCheck width="16" height="16" /></span>
                                                    </A>
                                                </div>
                                            }
                                        })}
                                    </Card>

                                    // Expiring Tickets Card
                                    <Card class="lg:col-span-4 p-6">
                                        <CardTitle class="text-sm">"Expiring Tickets"</CardTitle>
                                        <CardDescription class="mt-1">"Unfinished tickets with the closest deadlines"</CardDescription>
                                        <div class="mt-4 space-y-2.5">
                                            {if data.stats.expiring_tickets.is_empty() {
                                                view! {
                                                    <Empty class="py-6 border-0 bg-transparent">
                                                        <EmptyDescription>"No expiring tickets found for this project."</EmptyDescription>
                                                    </Empty>
                                                }.into_any()
                                            } else {
                                                data.stats.expiring_tickets.into_iter().map(|t| {
                                                    let nav = nav_expiring.clone();
                                                    let href = format!("/projects/{pid}/workflows/{}?ticket={}", t.workflow_id, t.ticket_id);
                                                    let urgent = t.days_left <= 2;
                                                    view! {
                                                        <button
                                                            type="button"
                                                            class="flex w-full items-center justify-between gap-2 rounded-md border border-border p-3 text-left hover:bg-brand-10 transition-colors cursor-pointer"
                                                            on:click=move |_| nav(&href, Default::default())
                                                        >
                                                            <span class="truncate text-xs font-medium text-foreground">{t.name}</span>
                                                            <Badge
                                                                variant=if urgent { BadgeVariant::Destructive } else { BadgeVariant::Muted }
                                                                size=BadgeSize::Sm
                                                                class="shrink-0"
                                                            >
                                                                {format!("{}d left", t.days_left)}
                                                            </Badge>
                                                        </button>
                                                    }
                                                }).collect_view().into_any()
                                            }}
                                        </div>
                                    </Card>
                                </div>
                            </div>
                        }.into_any()
                    }
                }}
            </Suspense>

            // Create/Edit Stage Modal
            <Modal open=Signal::derive(move || stage_modal_open.get()) on_close=request_close_stage>
                {move || {
                    let ed = editing_stage.get();
                    let is_edit = ed.is_some();
                    let title = match &ed {
                        Some(s) => format!("Edit Stage {}", s.name),
                        None => "Create New Stage".to_string(),
                    };
                    let ed_del = ed.clone();
                    view! {
                        <div>
                            <DialogTitle>{title}</DialogTitle>
                            <DialogDescription class="text-sm">
                                {if is_edit { "Update the stage details below." } else { "Fill in the details to create a new stage." }}
                            </DialogDescription>
                            <form on:submit=on_submit_stage class="mt-4 space-y-4" novalidate>
                                <FormField label="Stage Name" required=true error=Signal::derive(move || f_errors.get().get("name").cloned())>
                                    <Input
                                        value=f_name
                                        placeholder="e.g., Discovery & UX"
                                        has_error=Signal::derive(move || f_errors.get().contains_key("name"))
                                        on_input_cb=mark_dirty
                                    />
                                </FormField>
                                <FormField label="Description">
                                    <Textarea
                                        value=f_desc
                                        rows=3
                                        placeholder="Describe the objectives and scope of this stage..."
                                        on_input_cb=mark_dirty
                                    />
                                </FormField>
                                <div class="grid grid-cols-1 sm:grid-cols-2 gap-4">
                                    <FormField label="Plan Start" required=true error=Signal::derive(move || f_errors.get().get("plan_start").cloned())>
                                        <Input value=f_start r#type="datetime-local" has_error=Signal::derive(move || f_errors.get().contains_key("plan_start")) on_input_cb=mark_dirty />
                                    </FormField>
                                    <FormField label="Plan End" required=true error=Signal::derive(move || f_errors.get().get("plan_end").cloned())>
                                        <Input value=f_end r#type="datetime-local" has_error=Signal::derive(move || f_errors.get().contains_key("plan_end")) on_input_cb=mark_dirty />
                                    </FormField>
                                </div>
                                <DialogFooter class="mt-2 pt-2 justify-between">
                                    <div>
                                        {ed_del.map(|s| view! {
                                            <Button
                                                variant=ButtonVariant::Ghost
                                                size=ButtonSize::Sm
                                                class="text-destructive hover:bg-red-50 hover:text-destructive"
                                                attr:r#type="button"
                                                on:click=move |_| {
                                                    stage_modal_open.set(false);
                                                    delete_stage_target.set(Some(s.clone()));
                                                }
                                            >"Delete Stage"</Button>
                                        })}
                                    </div>
                                    <div class="flex gap-2">
                                        <Button variant=ButtonVariant::Outline attr:r#type="button" on:click=move |_| request_close_stage.run(())>"Cancel"</Button>
                                        <Button attr:r#type="submit" attr:disabled=move || f_submitting.get()>
                                            {move || if f_submitting.get() {
                                                if is_edit { "Saving…" } else { "Adding…" }
                                            } else if is_edit {
                                                "Save Changes"
                                            } else {
                                                "Add Stage"
                                            }}
                                        </Button>
                                    </div>
                                </DialogFooter>
                            </form>
                        </div>
                    }
                }}
            </Modal>

            <ConfirmationModal
                open=Signal::derive(move || discard_open.get())
                title="Discard Unsaved Changes?"
                description="You have unsaved information in this stage. Are you sure you want to discard your changes?"
                cancel_label="Keep Editing"
                confirm_label="Discard Changes"
                destructive=true
                on_cancel=Callback::new(move |()| discard_open.set(false))
                on_confirm=Callback::new(move |()| {
                    discard_open.set(false);
                    stage_modal_open.set(false);
                })
            />

            <ConfirmationModal
                open=Signal::derive(move || delete_stage_target.get().is_some())
                title="Delete Stage?"
                description="This action cannot be undone."
                confirm_label="Delete Stage"
                destructive=true
                busy=Signal::derive(move || delete_busy.get())
                on_cancel=Callback::new(move |()| delete_stage_target.set(None))
                on_confirm=Callback::new(move |()| {
                    let Some(target) = delete_stage_target.get_untracked() else { return; };
                    delete_busy.set(true);
                    let name = target.name.clone();
                    leptos::task::spawn_local(async move {
                        match delete_stage_fn(target.stage_id).await {
                            Ok(()) => {
                                toast.delete("Stage Deleted", format!("\"{name}\" has been deleted successfully."));
                                if selected_stage_id.get_untracked() == Some(target.stage_id) {
                                    selected_stage_id.set(None);
                                }
                                delete_stage_target.set(None);
                                reload.update(|n| *n += 1);
                            }
                            Err(e) => toast.error("Delete Failed", e.to_string()),
                        }
                        delete_busy.set(false);
                    });
                })
            />
        </AppShell>
    }
}
