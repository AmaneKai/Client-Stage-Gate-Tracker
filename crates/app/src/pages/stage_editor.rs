use crate::api::{
    create_module_fn, create_phase_fn, create_workflow_fn, delete_module_fn, delete_phase_fn,
    delete_workflow_fn, get_stage_tree_fn, reorder_phase_fn, reorder_workflow_fn, update_module_fn,
    update_phase_fn, update_workflow_fn,
};
use crate::shell::{AppShell, BreadcrumbItem, use_auth, use_breadcrumbs};
use crate::ui::{
    Alert, AlertVariant, BackLink, Badge, BadgeSize, BadgeVariant, Button, ButtonSize,
    ButtonVariant, Card, CardTitle, ConfirmationModal, DialogDescription, DialogFooter,
    DialogTitle, Divider, Empty, EmptyDescription, EmptyTitle, FormField, Input, Modal, PageHeader,
    PageSubtitle, PageTitle, Progress, Skeleton, Textarea, format_date_short,
    format_datetime_readable, from_datetime_local_input, to_datetime_local_input, use_toast,
};
use chrono::{DateTime, Utc};
use domain::{
    ModuleCreateInput, ModuleNodeDto, ModuleUpdateInput, PhaseCreateInput, PhaseNodeDto,
    PhaseUpdateInput, WorkflowCreateInput, WorkflowNodeDto, WorkflowUpdateInput,
    field_validation_errors,
};
use garde::Validate;
use icondata as i;
use leptos::prelude::*;
use leptos_icons::Icon;
use leptos_router::components::A;
use leptos_router::hooks::{use_params_map, use_query_map};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

#[cfg(target_arch = "wasm32")]
fn phase_storage_key(stage_id: Uuid) -> String {
    format!("stageEditorPhase:{stage_id}")
}

fn read_saved_phase(stage_id: Uuid) -> Option<usize> {
    #[cfg(target_arch = "wasm32")]
    {
        let key = phase_storage_key(stage_id);
        web_sys::window()
            .and_then(|w| w.session_storage().ok().flatten())
            .and_then(|s| s.get_item(&key).ok().flatten())
            .and_then(|v| v.parse::<usize>().ok())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = stage_id;
        None
    }
}

fn write_saved_phase(stage_id: Uuid, num: Option<usize>) {
    #[cfg(target_arch = "wasm32")]
    if let Some(storage) = web_sys::window().and_then(|w| w.session_storage().ok().flatten()) {
        let key = phase_storage_key(stage_id);
        match num {
            Some(n) => {
                let _ = storage.set_item(&key, &n.to_string());
            }
            None => {
                let _ = storage.remove_item(&key);
            }
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (stage_id, num);
    }
}

fn parse_plan_dates(
    start: &str,
    end: &str,
) -> Result<(DateTime<Utc>, DateTime<Utc>), HashMap<String, String>> {
    let ps = from_datetime_local_input(start);
    let pe = from_datetime_local_input(end);
    let mut errs = HashMap::new();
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
    if errs.is_empty() {
        Ok((ps.unwrap(), pe.unwrap()))
    } else {
        Err(errs)
    }
}

fn stage_skeleton() -> impl IntoView {
    view! {
        <div class="space-y-6 py-4">
            <Skeleton class="h-9 w-64" />
            <Skeleton class="h-44 w-full" />
            <Skeleton class="h-56 w-full" />
        </div>
    }
}

#[component]
fn PlanDateFields(
    start: RwSignal<String>,
    end: RwSignal<String>,
    errors: RwSignal<HashMap<String, String>>,
) -> impl IntoView {
    view! {
        <div class="grid grid-cols-2 gap-4">
            <FormField label="Plan Start" required=true error=Signal::derive(move || errors.get().get("plan_start").cloned())>
                <Input value=start r#type="datetime-local" has_error=Signal::derive(move || errors.get().contains_key("plan_start")) />
            </FormField>
            <FormField label="Plan End" required=true error=Signal::derive(move || errors.get().get("plan_end").cloned())>
                <Input value=end r#type="datetime-local" has_error=Signal::derive(move || errors.get().contains_key("plan_end")) />
            </FormField>
        </div>
    }
}

#[component]
pub fn StageEditorPage() -> impl IntoView {
    let auth = use_auth();
    let toast = use_toast();
    let bc = use_breadcrumbs();
    let params = use_params_map();
    let query = use_query_map();

    let project_id = Memo::new(move |_| {
        params
            .get()
            .get("projectId")
            .and_then(|s| Uuid::parse_str(&s).ok())
    });
    let stage_id = Memo::new(move |_| {
        params
            .get()
            .get("stageId")
            .and_then(|s| Uuid::parse_str(&s).ok())
    });

    let read_only = move || auth.profile.get().is_some_and(|p| p.is_client());
    let reload = RwSignal::new(0u32);
    let tree_res = Resource::new(
        move || (stage_id.get(), reload.get()),
        |(sid, _)| async move {
            match sid {
                Some(id) => get_stage_tree_fn(id).await,
                None => Err(ServerFnError::new("Invalid stage ID")),
            }
        },
    );

    // Restore active phase from ?phase=N or sessionStorage["stageEditorPhase:{stage_id}"]
    let active_phase = RwSignal::new(None::<usize>);
    let last_stage_id = RwSignal::new(None::<Uuid>);
    Effect::new(move |_| {
        let sid = stage_id.get();
        let stage_changed = sid != last_stage_id.get_untracked();
        if stage_changed {
            last_stage_id.set(sid);
            active_phase.set(None);
        }
        let q_phase = query
            .get()
            .get("phase")
            .and_then(|v| v.parse::<usize>().ok());
        let saved = sid.and_then(read_saved_phase);
        if let Some(n) = q_phase.or(saved)
            && (stage_changed || active_phase.get_untracked().is_none())
        {
            active_phase.set(Some(n));
        }
    });

    let select_phase = move |num: Option<usize>| {
        active_phase.set(num);
        if let Some(sid) = stage_id.get_untracked() {
            write_saved_phase(sid, num);
        }
        #[cfg(target_arch = "wasm32")]
        if let Some(win) = web_sys::window() {
            if let (Ok(loc), Ok(hist)) = (win.location().pathname(), win.history()) {
                let next_url = match num {
                    Some(n) => format!("{loc}?phase={n}"),
                    None => loc,
                };
                let _ =
                    hist.replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(&next_url));
            }
        }
    };

    Effect::new(move |_| {
        if let Some(Ok(tree)) = tree_res.get() {
            let current = active_phase.get_untracked();
            let valid = current.is_some_and(|n| tree.phases.iter().any(|p| p.number == n));
            if !valid {
                let fallback = tree.phases.first().map(|p| p.number);
                active_phase.set(fallback);
                write_saved_phase(tree.stage_id, fallback);
            }
            let pid = tree.project_id;
            let sid = tree.stage_id;
            let mut items = vec![
                BreadcrumbItem {
                    label: "Projects".to_string(),
                    href: Some("/projects".to_string()),
                },
                BreadcrumbItem {
                    label: tree.project_name.clone(),
                    href: Some(format!("/projects/{pid}")),
                },
                BreadcrumbItem {
                    label: tree.name.clone(),
                    href: active_phase
                        .get()
                        .map(|_| format!("/projects/{pid}/stages/{sid}")),
                },
            ];
            if let Some(pnum) = active_phase.get()
                && let Some(ph) = tree.phases.iter().find(|p| p.number == pnum)
            {
                items.push(BreadcrumbItem {
                    label: ph.name.clone(),
                    href: None,
                });
            }
            bc.set(items);
        }
    });

    // Drag-and-drop & accordion state
    let dragged_phase_id = RwSignal::new(None::<Uuid>);
    let dragged_wf_id = RwSignal::new(None::<(Uuid, Uuid)>); // (module_id, workflow_id)
    let expanded_modules = RwSignal::new(HashSet::<Uuid>::new());

    // Phase modal
    let phase_modal_open = RwSignal::new(false);
    let editing_phase = RwSignal::new(None::<PhaseNodeDto>);
    let delete_phase_target = RwSignal::new(None::<PhaseNodeDto>);
    let p_name = RwSignal::new(String::new());
    let p_desc = RwSignal::new(String::new());
    let p_start = RwSignal::new(String::new());
    let p_end = RwSignal::new(String::new());
    let p_errors = RwSignal::new(HashMap::<String, String>::new());
    let p_busy = RwSignal::new(false);

    // Module modal
    let module_modal_open = RwSignal::new(false);
    let module_target_phase_id = RwSignal::new(None::<Uuid>);
    let editing_module = RwSignal::new(None::<ModuleNodeDto>);
    let delete_module_target = RwSignal::new(None::<ModuleNodeDto>);
    let m_name = RwSignal::new(String::new());
    let m_start = RwSignal::new(String::new());
    let m_end = RwSignal::new(String::new());
    let m_errors = RwSignal::new(HashMap::<String, String>::new());
    let m_busy = RwSignal::new(false);

    // Workflow modal
    let wf_modal_open = RwSignal::new(false);
    let wf_target_module_id = RwSignal::new(None::<Uuid>);
    let editing_wf = RwSignal::new(None::<WorkflowNodeDto>);
    let delete_wf_target = RwSignal::new(None::<WorkflowNodeDto>);
    let w_name = RwSignal::new(String::new());
    let w_start = RwSignal::new(String::new());
    let w_end = RwSignal::new(String::new());
    let w_errors = RwSignal::new(HashMap::<String, String>::new());
    let w_busy = RwSignal::new(false);

    let open_add_phase = move |_| {
        editing_phase.set(None);
        p_name.set(String::new());
        p_desc.set(String::new());
        p_start.set(String::new());
        p_end.set(String::new());
        p_errors.set(HashMap::new());
        phase_modal_open.set(true);
    };

    let open_edit_phase = move |ph: PhaseNodeDto| {
        p_name.set(ph.name.clone());
        p_desc.set(ph.description.clone().unwrap_or_default());
        p_start.set(to_datetime_local_input(Some(ph.plan_start_at)));
        p_end.set(to_datetime_local_input(Some(ph.plan_end_at)));
        p_errors.set(HashMap::new());
        editing_phase.set(Some(ph));
        phase_modal_open.set(true);
    };

    let on_submit_phase = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (ps, pe) = match parse_plan_dates(&p_start.get_untracked(), &p_end.get_untracked()) {
            Ok(pair) => pair,
            Err(errs) => {
                p_errors.set(errs);
                return;
            }
        };

        if let Some(ed) = editing_phase.get_untracked() {
            let input = PhaseUpdateInput {
                phase_id: ed.phase_id,
                name: p_name.get_untracked(),
                description: p_desc.get_untracked(),
                plan_start: ps,
                plan_end: pe,
            };
            if let Err(rep) = input.validate() {
                p_errors.set(field_validation_errors(&rep));
                return;
            }
            p_errors.set(HashMap::new());
            p_busy.set(true);
            let pname = input.name.clone();
            leptos::task::spawn_local(async move {
                match update_phase_fn(input).await {
                    Ok(()) => {
                        toast.success(
                            "Phase Edited",
                            format!("\"{pname}\" has been edited successfully."),
                        );
                        phase_modal_open.set(false);
                        reload.update(|n| *n += 1);
                    }
                    Err(e) => toast.error("Edit Failed", e.to_string()),
                }
                p_busy.set(false);
            });
        } else {
            let Some(sid) = stage_id.get_untracked() else {
                return;
            };
            let input = PhaseCreateInput {
                stage_id: sid,
                name: p_name.get_untracked(),
                description: p_desc.get_untracked(),
                plan_start: ps,
                plan_end: pe,
            };
            if let Err(rep) = input.validate() {
                p_errors.set(field_validation_errors(&rep));
                return;
            }
            p_errors.set(HashMap::new());
            p_busy.set(true);
            let pname = input.name.clone();
            let tid = toast.loading(
                "Creating Phase",
                "Please wait while your phase is being created...",
            );
            leptos::task::spawn_local(async move {
                let res = create_phase_fn(input).await;
                toast.dismiss(tid);
                match res {
                    Ok(_) => {
                        toast.success(
                            "Phase Created",
                            format!("\"{pname}\" has been created successfully."),
                        );
                        phase_modal_open.set(false);
                        reload.update(|n| *n += 1);
                    }
                    Err(e) => toast.error("Creation Failed", e.to_string()),
                }
                p_busy.set(false);
            });
        }
    };

    let on_submit_module = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (ps, pe) = match parse_plan_dates(&m_start.get_untracked(), &m_end.get_untracked()) {
            Ok(pair) => pair,
            Err(errs) => {
                m_errors.set(errs);
                return;
            }
        };

        if let Some(ed) = editing_module.get_untracked() {
            let input = ModuleUpdateInput {
                module_id: ed.module_id,
                name: m_name.get_untracked(),
                plan_start: ps,
                plan_end: pe,
            };
            if let Err(rep) = input.validate() {
                m_errors.set(field_validation_errors(&rep));
                return;
            }
            m_errors.set(HashMap::new());
            m_busy.set(true);
            let mname = input.name.clone();
            leptos::task::spawn_local(async move {
                match update_module_fn(input).await {
                    Ok(()) => {
                        toast.success(
                            "Module Edited",
                            format!("\"{mname}\" has been edited successfully."),
                        );
                        module_modal_open.set(false);
                        reload.update(|n| *n += 1);
                    }
                    Err(e) => toast.error("Edit Failed", e.to_string()),
                }
                m_busy.set(false);
            });
        } else {
            let Some(ph_id) = module_target_phase_id.get_untracked() else {
                return;
            };
            let input = ModuleCreateInput {
                phase_id: ph_id,
                name: m_name.get_untracked(),
                plan_start: ps,
                plan_end: pe,
            };
            if let Err(rep) = input.validate() {
                m_errors.set(field_validation_errors(&rep));
                return;
            }
            m_errors.set(HashMap::new());
            m_busy.set(true);
            let mname = input.name.clone();
            let tid = toast.loading(
                "Creating Module",
                "Please wait while your module is being created...",
            );
            leptos::task::spawn_local(async move {
                let res = create_module_fn(input).await;
                toast.dismiss(tid);
                match res {
                    Ok(_) => {
                        toast.success(
                            "Module Added",
                            format!("\"{mname}\" has been added successfully."),
                        );
                        module_modal_open.set(false);
                        reload.update(|n| *n += 1);
                    }
                    Err(e) => toast.error("Creation Failed", e.to_string()),
                }
                m_busy.set(false);
            });
        }
    };

    let on_submit_wf = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (ps, pe) = match parse_plan_dates(&w_start.get_untracked(), &w_end.get_untracked()) {
            Ok(pair) => pair,
            Err(errs) => {
                w_errors.set(errs);
                return;
            }
        };

        if let Some(ed) = editing_wf.get_untracked() {
            let input = WorkflowUpdateInput {
                workflow_id: ed.workflow_id,
                name: w_name.get_untracked(),
                plan_start: ps,
                plan_end: pe,
            };
            if let Err(rep) = input.validate() {
                w_errors.set(field_validation_errors(&rep));
                return;
            }
            w_errors.set(HashMap::new());
            w_busy.set(true);
            let wname = input.name.clone();
            leptos::task::spawn_local(async move {
                match update_workflow_fn(input).await {
                    Ok(()) => {
                        toast.success(
                            "Workflow Edited",
                            format!("\"{wname}\" has been edited successfully."),
                        );
                        wf_modal_open.set(false);
                        reload.update(|n| *n += 1);
                    }
                    Err(e) => toast.error("Edit Failed", e.to_string()),
                }
                w_busy.set(false);
            });
        } else {
            let Some(mid) = wf_target_module_id.get_untracked() else {
                return;
            };
            let input = WorkflowCreateInput {
                module_id: mid,
                name: w_name.get_untracked(),
                plan_start: ps,
                plan_end: pe,
                is_approved: false,
            };
            if let Err(rep) = input.validate() {
                w_errors.set(field_validation_errors(&rep));
                return;
            }
            w_errors.set(HashMap::new());
            w_busy.set(true);
            let wname = input.name.clone();
            let tid = toast.loading(
                "Creating Workflow",
                "Please wait while your workflow is being created...",
            );
            leptos::task::spawn_local(async move {
                let res = create_workflow_fn(input).await;
                toast.dismiss(tid);
                match res {
                    Ok(_) => {
                        toast.success(
                            "Workflow Created",
                            format!("\"{wname}\" has been created successfully."),
                        );
                        wf_modal_open.set(false);
                        reload.update(|n| *n += 1);
                    }
                    Err(e) => toast.error("Creation Failed", e.to_string()),
                }
                w_busy.set(false);
            });
        }
    };

    view! {
        <AppShell>
            {move || {
                let back_href = project_id.get().map(|id| format!("/projects/{id}")).unwrap_or_else(|| "/projects".to_string());
                view! { <BackLink href=back_href /> }
            }}

            <Suspense fallback=stage_skeleton>
                {move || match tree_res.get() {
                    None => stage_skeleton().into_any(),
                    Some(Err(_)) => view! { <Alert variant=AlertVariant::Destructive>"Failed to load stage data."</Alert> }.into_any(),
                    Some(Ok(tree)) => {
                        let pid = tree.project_id;
                        let phases = tree.phases.clone();
                        let total_phases = phases.len();
                        let last_done_idx = phases.iter().rposition(|p| p.actual_end_at.is_some());
                        let progress_pct = if total_phases > 1 {
                            last_done_idx.map(|idx| (idx as f64 / (total_phases - 1) as f64) * 100.0).unwrap_or(0.0)
                        } else {
                            0.0
                        };
                        let current_phase = active_phase
                            .get()
                            .and_then(|num| phases.iter().find(|p| p.number == num).cloned());
                        let current_phase_bar = current_phase.clone();

                        view! {
                            <div class="space-y-8">
                                <PageHeader class="items-end">
                                    <div>
                                        <PageTitle>{tree.name.clone()}</PageTitle>
                                        <PageSubtitle>
                                            {tree.description.clone().unwrap_or_else(|| "Define project phases, modules, and workflows.".to_string())}
                                        </PageSubtitle>
                                    </div>
                                    <Show when=move || !read_only()>
                                        <Button attr:r#type="button" on:click=open_add_phase>
                                            <Icon icon=i::LuPlus width="16" height="16" />
                                            <span>"Add Phase"</span>
                                        </Button>
                                    </Show>
                                </PageHeader>

                                // PhaseCard horizontal stepper
                                <Card class="p-6 space-y-6">
                                    {if phases.is_empty() {
                                        view! {
                                            <Empty class="border-0 bg-transparent">
                                                <EmptyTitle>"No phases yet"</EmptyTitle>
                                                <EmptyDescription>"Click Add Phase above to create your first phase."</EmptyDescription>
                                            </Empty>
                                        }.into_any()
                                    } else {
                                        view! {
                                            <div class="relative overflow-x-auto pt-3 pb-2 px-2 hide-scrollbar">
                                                <div class="relative inline-flex items-start w-fit">
                                                    {(total_phases > 1).then(|| view! {
                                                        <div class="absolute h-0.5 bg-warm-gray-200" style="top: 30px; left: 65px; right: 65px;">
                                                            <div class="h-full bg-brand-600 transition-all" style=format!("width: {progress_pct:.1}%;")></div>
                                                        </div>
                                                    })}
                                                    {phases.iter().map(|ph| {
                                                        let ph_id = ph.phase_id;
                                                        let ph_num = ph.number;
                                                        let ph_edit = StoredValue::new(ph.clone());
                                                        let ph_edit_lbl = StoredValue::new(format!("Edit phase {}", ph.name));
                                                        let is_completed = ph.actual_end_at.is_some();
                                                        let is_selected = active_phase.get() == Some(ph_num);
                                                        let circle_cls = if is_completed {
                                                            "bg-brand-600 text-white border-brand-600"
                                                        } else if is_selected {
                                                            "bg-neutral-surface text-brand-600 border-brand-600 ring-4 ring-brand-100"
                                                        } else {
                                                            "bg-neutral-surface text-muted-foreground border-warm-gray-200"
                                                        };

                                                        view! {
                                                            <div
                                                                draggable=move || (!read_only()).to_string()
                                                                class="group relative flex flex-col items-center text-center shrink-0 cursor-pointer border border-transparent p-1 transition-all"
                                                                style="width: 130px;"
                                                                on:click=move |_| select_phase(Some(ph_num))
                                                                on:dragstart=move |_| dragged_phase_id.set(Some(ph_id))
                                                                on:dragover=move |ev| { if !read_only() { ev.prevent_default(); } }
                                                                on:drop=move |ev| {
                                                                    ev.prevent_default();
                                                                    if read_only() { return; }
                                                                    if let Some(src_id) = dragged_phase_id.get_untracked() {
                                                                        dragged_phase_id.set(None);
                                                                        if src_id != ph_id {
                                                                            leptos::task::spawn_local(async move {
                                                                                match reorder_phase_fn(src_id, ph_num).await {
                                                                                    Ok(()) => reload.update(|n| *n += 1),
                                                                                    Err(e) => toast.error("Reorder Failed", e.to_string()),
                                                                                }
                                                                            });
                                                                        }
                                                                    }
                                                                }
                                                            >
                                                                <div class=format!("relative z-10 flex h-13 w-13 items-center justify-center rounded-full border-2 text-sm font-semibold {circle_cls}")>
                                                                    {if is_completed {
                                                                        view! { <Icon icon=i::LuCheck width="18" height="18" /> }.into_any()
                                                                    } else {
                                                                        view! { <span>{ph_num}</span> }.into_any()
                                                                    }}
                                                                    <Show when=move || !read_only()>
                                                                        <button
                                                                            type="button"
                                                                            title=ph_edit_lbl.get_value()
                                                                            aria-label=ph_edit_lbl.get_value()
                                                                            class="absolute -right-1 -top-1 hidden group-hover:flex h-6 w-6 items-center justify-center rounded-full border border-brand-100 bg-neutral-surface text-brand-600 shadow hover:bg-brand-50 cursor-pointer"
                                                                            on:click=move |ev| {
                                                                                ev.stop_propagation();
                                                                                open_edit_phase(ph_edit.get_value());
                                                                            }
                                                                        >
                                                                            <Icon icon=i::LuPencil width="11" height="11" />
                                                                        </button>
                                                                    </Show>
                                                                </div>
                                                                <p class="mt-2.5 text-xs font-medium text-foreground truncate w-full px-1">{ph.name.clone()}</p>
                                                                {if is_completed {
                                                                    Some(view! { <Badge variant=BadgeVariant::Success size=BadgeSize::Sm class="mt-1">"Completed"</Badge> }.into_any())
                                                                } else if is_selected {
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

                                    // Selected Phase Planned vs Actual bar
                                    {current_phase_bar.as_ref().map(|ph| view! {
                                        <Divider />
                                        <div class="flex flex-wrap items-center justify-between gap-4">
                                            <div>
                                                <h4 class="text-sm font-semibold text-foreground">{format!("Phase {}: {}", ph.number, ph.name)}</h4>
                                                <p class="text-xs text-muted-foreground mt-0.5">
                                                    {ph.description.clone().unwrap_or_else(|| "No description provided.".to_string())}
                                                </p>
                                            </div>
                                            <div class="flex flex-wrap gap-6 text-xs">
                                                <div>
                                                    <span class="font-semibold uppercase tracking-wider text-muted-foreground">"Planned"</span>
                                                    <p class="mt-0.5 font-medium text-foreground">
                                                        {format!("{} — {}", format_date_short(ph.plan_start_at), format_date_short(ph.plan_end_at))}
                                                    </p>
                                                </div>
                                                <div>
                                                    <span class="font-semibold uppercase tracking-wider text-muted-foreground">"Actual"</span>
                                                    <p class="mt-0.5 font-medium text-foreground">
                                                        {format!(
                                                            "{} — {}",
                                                            ph.actual_start_at.map(format_date_short).unwrap_or_else(|| "Not started".to_string()),
                                                            ph.actual_end_at.map(format_date_short).unwrap_or_else(|| "Not finished".to_string())
                                                        )}
                                                    </p>
                                                </div>
                                            </div>
                                        </div>
                                    })}
                                </Card>

                                // ModuleCard accordion list
                                <Card class="p-6 space-y-4">
                                    <div class="flex items-center justify-between">
                                        <CardTitle>"Modules"</CardTitle>
                                        {current_phase.as_ref().map(|ph| {
                                            let ph_id = ph.phase_id;
                                            view! {
                                                <Show when=move || !read_only()>
                                                    <Button
                                                        size=ButtonSize::Sm
                                                        attr:r#type="button"
                                                        on:click=move |_| {
                                                            editing_module.set(None);
                                                            module_target_phase_id.set(Some(ph_id));
                                                            m_name.set(String::new());
                                                            m_start.set(String::new());
                                                            m_end.set(String::new());
                                                            m_errors.set(HashMap::new());
                                                            module_modal_open.set(true);
                                                        }
                                                    >
                                                        <Icon icon=i::LuPlus width="14" height="14" />
                                                        <span>"Add Module"</span>
                                                    </Button>
                                                </Show>
                                            }
                                        })}
                                    </div>

                                    {match current_phase {
                                        None => view! {
                                            <Empty class="border-0 bg-transparent">
                                                <EmptyTitle>"No phase selected"</EmptyTitle>
                                                <EmptyDescription>"Select a phase from the stepper above to manage its modules"</EmptyDescription>
                                            </Empty>
                                        }.into_any(),
                                        Some(ph) if ph.modules.is_empty() => view! {
                                            <Empty class="border-0 bg-transparent">
                                                <EmptyTitle>"No modules yet for this phase."</EmptyTitle>
                                                <EmptyDescription>"Click Add Module to create one."</EmptyDescription>
                                            </Empty>
                                        }.into_any(),
                                        Some(ph) => {
                                            let now = Utc::now();
                                            view! {
                                                <div class="space-y-3">
                                                    {ph.modules.into_iter().map(|m| {
                                                        let mid = m.module_id;
                                                        let m_edit = StoredValue::new(m.clone());
                                                        let m_del = StoredValue::new(m.clone());
                                                        let m_workflows = StoredValue::new(m.workflows.clone());
                                                        let is_open = move || expanded_modules.get().contains(&mid);
                                                        let actual_start = m.actual_start_at.unwrap_or(m.plan_start_at);
                                                        let delay_days = (actual_start - m.plan_start_at).num_days();
                                                        let deadline_text = if let Some(ae) = m.actual_end_at {
                                                            let suffix = if ae > m.plan_end_at { "(Late)" } else { "(On-time)" };
                                                            format!("Deadline: {} {suffix}", format_datetime_readable(m.plan_end_at))
                                                        } else if m.plan_end_at < now {
                                                            format!("Overdue: {}", format_datetime_readable(m.plan_end_at))
                                                        } else {
                                                            format!("Deadline: {}", format_datetime_readable(m.plan_end_at))
                                                        };
                                                        let deadline_cls = if let Some(ae) = m.actual_end_at {
                                                            if ae > m.plan_end_at { "text-red-500 font-bold" } else { "text-emerald-500 font-medium" }
                                                        } else {
                                                            let days = (m.plan_end_at - now).num_days();
                                                            if days < 0 { "text-red-500 font-bold" } else if days <= 3 { "text-amber-500 font-medium" } else { "text-slate-500" }
                                                        };
                                                        let subtitle_str = if let Some(ae) = m.actual_end_at {
                                                            format!("Started: {} – Ended: {}", format_date_short(actual_start), format_date_short(ae))
                                                        } else if actual_start <= now {
                                                            if delay_days > 0 {
                                                                format!("Started: {} ({delay_days} days late)", format_date_short(actual_start))
                                                            } else {
                                                                format!("Started: {}", format_date_short(actual_start))
                                                            }
                                                        } else {
                                                            format!("Starting: {}", format_date_short(m.plan_start_at))
                                                        };

                                                        view! {
                                                            <div class="rounded-lg border border-border overflow-hidden">
                                                                <div
                                                                    class="flex flex-wrap items-center justify-between gap-3 bg-neutral-surface-subtle px-4 py-3.5 cursor-pointer hover:bg-muted/30"
                                                                    on:click=move |_| {
                                                                        expanded_modules.update(|s| { if !s.remove(&mid) { s.insert(mid); } });
                                                                    }
                                                                >
                                                                    <div class="flex items-center gap-3 min-w-0">
                                                                        <span class="text-muted-foreground">
                                                                            {move || if is_open() {
                                                                                view! { <Icon icon=i::LuChevronDown width="16" height="16" /> }.into_any()
                                                                            } else {
                                                                                view! { <Icon icon=i::LuChevronRight width="16" height="16" /> }.into_any()
                                                                            }}
                                                                        </span>
                                                                        <div class="min-w-0">
                                                                            <p class="text-sm font-semibold text-foreground truncate">{m.name.clone()}</p>
                                                                            <p class="text-xs text-muted-foreground">{subtitle_str}</p>
                                                                        </div>
                                                                    </div>
                                                                    <div class="flex items-center gap-2">
                                                                        <span class=format!("rounded-md border border-indigo-100 bg-indigo-50 px-2.5 py-1 text-xs {deadline_cls}")>
                                                                            {deadline_text}
                                                                        </span>
                                                                        <Show when=move || !read_only()>
                                                                            <Button
                                                                                variant=ButtonVariant::Ghost size=ButtonSize::IconSm
                                                                                class="text-muted-foreground hover:text-brand-600"
                                                                                attr:r#type="button" attr:title="Edit module"
                                                                                on:click=move |ev| {
                                                                                    ev.stop_propagation();
                                                                                    let me = m_edit.get_value();
                                                                                    m_name.set(me.name.clone());
                                                                                    m_start.set(to_datetime_local_input(Some(me.plan_start_at)));
                                                                                    m_end.set(to_datetime_local_input(Some(me.plan_end_at)));
                                                                                    m_errors.set(HashMap::new());
                                                                                    editing_module.set(Some(me));
                                                                                    module_modal_open.set(true);
                                                                                }
                                                                            >
                                                                                <Icon icon=i::LuPencil width="14" height="14" />
                                                                            </Button>
                                                                            <Button
                                                                                variant=ButtonVariant::Ghost size=ButtonSize::IconSm
                                                                                class="text-muted-foreground hover:bg-red-50 hover:text-destructive"
                                                                                attr:r#type="button" attr:title="Delete module"
                                                                                on:click=move |ev| {
                                                                                    ev.stop_propagation();
                                                                                    delete_module_target.set(Some(m_del.get_value()));
                                                                                }
                                                                            >
                                                                                <Icon icon=i::LuTrash2 width="14" height="14" />
                                                                            </Button>
                                                                        </Show>
                                                                    </div>
                                                                </div>

                                                                <Show when=is_open>
                                                                    <div id=format!("module-workflows-{mid}") class="border-t border-border bg-neutral-surface p-4 space-y-2.5">
                                                                        {m_workflows.get_value().into_iter().map(|wf| {
                                                                            let wfid = wf.workflow_id;
                                                                            let wf_num = wf.number;
                                                                            let wf_progress = wf.progress as f64;
                                                                            let wf_edit = StoredValue::new(wf.clone());
                                                                            let wf_del = StoredValue::new(wf.clone());
                                                                            let is_ended = wf.actual_end_at.is_some();
                                                                            let wf_start = wf.actual_start_at.unwrap_or(wf.plan_start_at);
                                                                            let start_delay = (wf_start - wf.plan_start_at).num_days();
                                                                            let wf_start_lbl = if let Some(ae) = wf.actual_end_at {
                                                                                format!("Started: {} — Ended: {}", format_date_short(wf_start), format_date_short(ae))
                                                                            } else if wf.actual_start_at.is_some() || wf.plan_start_at <= now {
                                                                                if start_delay > 0 {
                                                                                    format!("Started: {} ({start_delay}d late)", format_date_short(wf_start))
                                                                                } else {
                                                                                    format!("Started: {}", format_date_short(wf_start))
                                                                                }
                                                                            } else {
                                                                                format!("Starting: {}", format_date_short(wf.plan_start_at))
                                                                            };
                                                                            let (dl_cls, dl_suffix) = if let Some(ae) = wf.actual_end_at {
                                                                                if ae > wf.plan_end_at { ("text-red-600", " · LATE") } else { ("text-emerald-600", " · ON TIME") }
                                                                            } else {
                                                                                let days = (wf.plan_end_at - now).num_days();
                                                                                if days < 0 { ("text-red-600", " · OVERDUE") } else if days <= 3 { ("text-amber-600", " · DUE SOON") } else { ("text-slate-400", "") }
                                                                            };

                                                                            view! {
                                                                                <div
                                                                                    draggable=move || (!read_only()).to_string()
                                                                                    class="flex flex-wrap items-center justify-between gap-4 rounded-md border border-border px-4 py-3 hover:border-brand-200 transition-colors"
                                                                                    on:dragstart=move |_| dragged_wf_id.set(Some((mid, wfid)))
                                                                                    on:dragover=move |ev| { if !read_only() { ev.prevent_default(); } }
                                                                                    on:drop=move |ev| {
                                                                                        ev.prevent_default();
                                                                                        if read_only() { return; }
                                                                                        if let Some((src_mid, src_wfid)) = dragged_wf_id.get_untracked() {
                                                                                            dragged_wf_id.set(None);
                                                                                            if src_mid == mid && src_wfid != wfid {
                                                                                                leptos::task::spawn_local(async move {
                                                                                                    match reorder_workflow_fn(src_wfid, wf_num).await {
                                                                                                        Ok(()) => reload.update(|n| *n += 1),
                                                                                                        Err(e) => toast.error("Reorder Failed", e.to_string()),
                                                                                                    }
                                                                                                });
                                                                                            }
                                                                                        }
                                                                                    }
                                                                                >
                                                                                    <div class="min-w-0 flex-1">
                                                                                        <A href=format!("/projects/{pid}/workflows/{wfid}") attr:class="text-sm font-semibold text-foreground hover:text-brand-600 transition-colors">
                                                                                            {wf.name.clone()}
                                                                                        </A>
                                                                                        <p class="text-xs text-muted-foreground mt-0.5">{wf_start_lbl}</p>
                                                                                    </div>

                                                                                    <div class="text-right">
                                                                                        <p class="text-[10px] uppercase tracking-wider text-muted-foreground">"Deadline"</p>
                                                                                        <p class=format!("text-xs font-medium {dl_cls}")>
                                                                                            {format!("{}{dl_suffix}", format_date_short(wf.plan_end_at))}
                                                                                        </p>
                                                                                    </div>

                                                                                    <div class="w-36">
                                                                                        <div class="flex justify-between text-[11px] text-muted-foreground mb-1">
                                                                                            <span>{format!("{} Tickets", wf.ticket_count)}</span>
                                                                                            <span>{if wf.ticket_count == 0 { "- %".to_string() } else { format!("{}%", wf.progress) }}</span>
                                                                                        </div>
                                                                                        <Progress
                                                                                            value=Signal::derive(move || wf_progress)
                                                                                            class=if wf.ticket_count == 0 { "h-1.5 bg-slate-100" } else { "h-1.5 bg-slate-200" }
                                                                                            indicator_class="bg-brand-500"
                                                                                        />
                                                                                    </div>

                                                                                    <div class="flex items-center gap-1">
                                                                                        <Show when=move || !read_only() && !is_ended>
                                                                                            <Button
                                                                                                variant=ButtonVariant::Ghost size=ButtonSize::IconSm
                                                                                                class="text-muted-foreground hover:text-brand-600"
                                                                                                attr:r#type="button" attr:title="Edit workflow"
                                                                                                on:click=move |_| {
                                                                                                    let we = wf_edit.get_value();
                                                                                                    w_name.set(we.name.clone());
                                                                                                    w_start.set(to_datetime_local_input(Some(we.plan_start_at)));
                                                                                                    w_end.set(to_datetime_local_input(Some(we.plan_end_at)));
                                                                                                    w_errors.set(HashMap::new());
                                                                                                    editing_wf.set(Some(we));
                                                                                                    wf_modal_open.set(true);
                                                                                                }
                                                                                            >
                                                                                                <Icon icon=i::LuPencil width="14" height="14" />
                                                                                            </Button>
                                                                                        </Show>
                                                                                        <Show when=move || !read_only()>
                                                                                            <Button
                                                                                                variant=ButtonVariant::Ghost size=ButtonSize::IconSm
                                                                                                class="text-muted-foreground hover:bg-red-50 hover:text-destructive"
                                                                                                attr:r#type="button" attr:title="Delete workflow"
                                                                                                on:click=move |_| delete_wf_target.set(Some(wf_del.get_value()))
                                                                                            >
                                                                                                <Icon icon=i::LuTrash2 width="14" height="14" />
                                                                                            </Button>
                                                                                        </Show>
                                                                                    </div>
                                                                                </div>
                                                                            }
                                                                        }).collect_view()}

                                                                        <Show when=move || !read_only()>
                                                                            <Button
                                                                                variant=ButtonVariant::Outline size=ButtonSize::Sm
                                                                                class="border-dashed border-brand-200 text-brand-600 hover:bg-brand-10"
                                                                                attr:r#type="button"
                                                                                on:click=move |_| {
                                                                                    editing_wf.set(None);
                                                                                    wf_target_module_id.set(Some(mid));
                                                                                    w_name.set(String::new());
                                                                                    w_start.set(String::new());
                                                                                    w_end.set(String::new());
                                                                                    w_errors.set(HashMap::new());
                                                                                    wf_modal_open.set(true);
                                                                                }
                                                                            >
                                                                                <Icon icon=i::LuPlus width="13" height="13" />
                                                                                <span>"Add Workflow"</span>
                                                                            </Button>
                                                                        </Show>
                                                                    </div>
                                                                </Show>
                                                            </div>
                                                        }
                                                    }).collect_view()}
                                                </div>
                                            }.into_any()
                                        }
                                    }}
                                </Card>
                            </div>
                        }.into_any()
                    }
                }}
            </Suspense>

            // Phase Modal
            <Modal open=Signal::derive(move || phase_modal_open.get()) on_close=Callback::new(move |()| phase_modal_open.set(false))>
                {move || {
                    let ed = editing_phase.get();
                    let is_edit = ed.is_some();
                    let ed_del = ed.clone();
                    view! {
                        <div>
                            <DialogTitle>{match &ed { Some(p) => format!("Edit Phase {}", p.number), None => "Create New Phase".to_string() }}</DialogTitle>
                            <DialogDescription class="text-sm">
                                {if is_edit { "Update the phase details." } else { "Fill in the details to create a new phase." }}
                            </DialogDescription>
                            <form on:submit=on_submit_phase class="mt-4 space-y-4" novalidate>
                                <FormField label="Phase Name" required=true error=Signal::derive(move || p_errors.get().get("name").cloned())>
                                    <Input value=p_name placeholder="e.g., Discovery" has_error=Signal::derive(move || p_errors.get().contains_key("name")) />
                                </FormField>
                                <FormField label="Description">
                                    <Textarea value=p_desc rows=3 placeholder="Describe the objectives and scope of this phase..." />
                                </FormField>
                                <PlanDateFields start=p_start end=p_end errors=p_errors />
                                <DialogFooter class="mt-2 pt-2 justify-between">
                                    <div>
                                        {ed_del.map(|p| view! {
                                            <Button
                                                variant=ButtonVariant::Ghost size=ButtonSize::Sm
                                                class="text-destructive hover:bg-red-50 hover:text-destructive"
                                                attr:r#type="button"
                                                on:click=move |_| {
                                                    phase_modal_open.set(false);
                                                    delete_phase_target.set(Some(p.clone()));
                                                }
                                            >"Delete Phase"</Button>
                                        })}
                                    </div>
                                    <div class="flex gap-2">
                                        <Button variant=ButtonVariant::Outline attr:r#type="button" on:click=move |_| phase_modal_open.set(false)>"Cancel"</Button>
                                        <Button attr:r#type="submit" attr:disabled=move || p_busy.get()>
                                            {if is_edit { "Save Changes" } else { "Add Phase" }}
                                        </Button>
                                    </div>
                                </DialogFooter>
                            </form>
                        </div>
                    }
                }}
            </Modal>

            // Module Modal
            <Modal open=Signal::derive(move || module_modal_open.get()) on_close=Callback::new(move |()| module_modal_open.set(false))>
                {move || {
                    let is_edit = editing_module.get().is_some();
                    view! {
                        <div>
                            <DialogTitle>{if is_edit { "Edit Module" } else { "Create New Module" }}</DialogTitle>
                            <DialogDescription class="text-sm">
                                {if is_edit { "Update the module details below." } else { "Fill in the details to create a new module." }}
                            </DialogDescription>
                            <form on:submit=on_submit_module class="mt-4 space-y-4" novalidate>
                                <FormField label="Module Name" required=true error=Signal::derive(move || m_errors.get().get("name").cloned())>
                                    <Input value=m_name placeholder="e.g., Authentication & Identity" has_error=Signal::derive(move || m_errors.get().contains_key("name")) />
                                </FormField>
                                <PlanDateFields start=m_start end=m_end errors=m_errors />
                                <DialogFooter class="mt-2 pt-2">
                                    <Button variant=ButtonVariant::Outline attr:r#type="button" on:click=move |_| module_modal_open.set(false)>"Cancel"</Button>
                                    <Button attr:r#type="submit" attr:disabled=move || m_busy.get()>
                                        {if is_edit { "Save Changes" } else { "Add Module" }}
                                    </Button>
                                </DialogFooter>
                            </form>
                        </div>
                    }
                }}
            </Modal>

            // Workflow Modal
            <Modal open=Signal::derive(move || wf_modal_open.get()) on_close=Callback::new(move |()| wf_modal_open.set(false))>
                {move || {
                    let is_edit = editing_wf.get().is_some();
                    view! {
                        <div>
                            <DialogTitle>{if is_edit { "Edit Workflow" } else { "Create New Workflow" }}</DialogTitle>
                            <DialogDescription class="text-sm">
                                {if is_edit { "Update the workflow details below." } else { "Fill in the details to create a new workflow." }}
                            </DialogDescription>
                            <form on:submit=on_submit_wf class="mt-4 space-y-4" novalidate>
                                <FormField label="Workflow Name" required=true error=Signal::derive(move || w_errors.get().get("name").cloned())>
                                    <Input value=w_name placeholder="e.g., User Login Flow" has_error=Signal::derive(move || w_errors.get().contains_key("name")) />
                                </FormField>
                                <PlanDateFields start=w_start end=w_end errors=w_errors />
                                <DialogFooter class="mt-2 pt-2">
                                    <Button variant=ButtonVariant::Outline attr:r#type="button" on:click=move |_| wf_modal_open.set(false)>"Cancel"</Button>
                                    <Button attr:r#type="submit" attr:disabled=move || w_busy.get()>
                                        {if is_edit { "Save Changes" } else { "Create Workflow" }}
                                    </Button>
                                </DialogFooter>
                            </form>
                        </div>
                    }
                }}
            </Modal>

            // Delete Confirms
            <ConfirmationModal
                open=Signal::derive(move || delete_phase_target.get().is_some())
                title=Signal::derive(move || format!("Delete Phase {}", delete_phase_target.get().map(|p| p.number.to_string()).unwrap_or_default()))
                description="Are you sure you want to delete this phase? This action cannot be undone."
                confirm_label="Delete Phase"
                destructive=true
                on_cancel=Callback::new(move |()| delete_phase_target.set(None))
                on_confirm=Callback::new(move |()| {
                    let Some(ph) = delete_phase_target.get_untracked() else { return; };
                    leptos::task::spawn_local(async move {
                        match delete_phase_fn(ph.phase_id).await {
                            Ok(()) => {
                                toast.delete("Phase Deleted", format!("\"{}\" has been deleted successfully.", ph.name));
                                if active_phase.get_untracked() == Some(ph.number) { select_phase(None); }
                                delete_phase_target.set(None);
                                reload.update(|n| *n += 1);
                            }
                            Err(e) => toast.error("Delete Failed", e.to_string()),
                        }
                    });
                })
            />

            <ConfirmationModal
                open=Signal::derive(move || delete_module_target.get().is_some())
                title="Delete Module?"
                description="Are you sure you want to delete this module? This action cannot be undone."
                confirm_label="Delete Module"
                destructive=true
                on_cancel=Callback::new(move |()| delete_module_target.set(None))
                on_confirm=Callback::new(move |()| {
                    let Some(m) = delete_module_target.get_untracked() else { return; };
                    leptos::task::spawn_local(async move {
                        match delete_module_fn(m.module_id).await {
                            Ok(()) => {
                                toast.delete("Module Deleted", "Module has been deleted successfully.");
                                delete_module_target.set(None);
                                reload.update(|n| *n += 1);
                            }
                            Err(e) => toast.error("Delete Failed", e.to_string()),
                        }
                    });
                })
            />

            <ConfirmationModal
                open=Signal::derive(move || delete_wf_target.get().is_some())
                title=Signal::derive(move || format!("Delete {}?", delete_wf_target.get().map(|w| w.name).unwrap_or_default()))
                description="Are you sure you want to delete this workflow? This action cannot be undone."
                confirm_label="Delete Workflow"
                destructive=true
                on_cancel=Callback::new(move |()| delete_wf_target.set(None))
                on_confirm=Callback::new(move |()| {
                    let Some(w) = delete_wf_target.get_untracked() else { return; };
                    leptos::task::spawn_local(async move {
                        match delete_workflow_fn(w.workflow_id).await {
                            Ok(()) => {
                                toast.delete("Workflow Deleted", format!("\"{}\" has been deleted successfully.", w.name));
                                delete_wf_target.set(None);
                                reload.update(|n| *n += 1);
                            }
                            Err(e) => toast.error("Delete Failed", e.to_string()),
                        }
                    });
                })
            />
        </AppShell>
    }
}
