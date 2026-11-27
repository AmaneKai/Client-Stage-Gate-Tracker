use crate::api::{
    create_tag_fn, create_ticket_comment_fn, create_ticket_fn, delete_tag_fn, delete_ticket_fn,
    get_ticket_activity_fn, get_workflow_context_fn, list_issues_fn, list_tags_fn, update_tag_fn,
    update_ticket_fn, update_ticket_parent_fn, update_ticket_status_fn,
};
use crate::shell::{AppShell, BreadcrumbItem, use_auth, use_breadcrumbs};
#[cfg(target_arch = "wasm32")]
use crate::ui::create_file_object_url;
use crate::ui::{
    Alert, AlertVariant, BackLink, Badge, BadgeSize, BadgeVariant, Button, ButtonSize,
    ButtonVariant, CardHeader, ColorPicker, ConfirmationModal, DialogDescription, DialogFooter,
    DialogTitle, Divider, Empty, EmptyDescription, FormField, ImageLightbox, Input, Label,
    LackingStatus, Modal, PageHeader, PageSubtitle, PageTitle, Progress, SelectNative, Skeleton,
    Table, TableBody, TableCell, TableHead, TableHeader, TableRow, TagBadge, Textarea, cn,
    format_date_short, format_datetime_readable, from_datetime_local_input, revoke_object_url,
    to_datetime_local_input, upload_image_files, use_toast,
};
use chrono::Utc;
use domain::{
    ApiMethod, CommentDto, DeleteTicketMode, HistoryAction, HistoryEventDto, IssueDto, IssueStatus,
    TagCreateInput, TagDto, TagUpdateInput, TicketAssigneeDto, TicketCreateInput, TicketDto,
    TicketStatus, TicketUpdateInput, WorkflowContextDto, avatar_color, field_validation_errors,
    get_initials, ticket_code,
};
use garde::Validate;
use icondata as i;
use leptos::prelude::*;
use leptos_icons::Icon;
use leptos_router::hooks::{use_params_map, use_query_map};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

#[component]
pub fn TicketBoardPage() -> impl IntoView {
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
    let workflow_id = Memo::new(move |_| {
        params
            .get()
            .get("workflowId")
            .and_then(|s| Uuid::parse_str(&s).ok())
    });

    let read_only = move || auth.profile.get().is_some_and(|p| p.is_client());
    let reload = RwSignal::new(0u32);
    let ctx_res = Resource::new(
        move || (workflow_id.get(), reload.get()),
        |(wfid, _)| async move {
            match wfid {
                Some(id) => get_workflow_context_fn(id).await,
                None => Err(ServerFnError::new("Invalid workflow ID")),
            }
        },
    );

    let tags_reload = RwSignal::new(0u32);
    let tags_res = Resource::new(
        move || tags_reload.get(),
        |_| async move { list_tags_fn().await.unwrap_or_default() },
    );

    let issues_res = Resource::new(
        move || (project_id.get(), reload.get()),
        |(pid, _)| async move {
            match pid {
                Some(id) => list_issues_fn(id).await.unwrap_or_default(),
                None => vec![],
            }
        },
    );

    Effect::new(move |_| {
        if let Some(Ok(ctx)) = ctx_res.get() {
            bc.set(vec![
                BreadcrumbItem {
                    label: "Projects".to_string(),
                    href: Some("/projects".to_string()),
                },
                BreadcrumbItem {
                    label: ctx.project_name.clone(),
                    href: Some(format!("/projects/{}", ctx.project_id)),
                },
                BreadcrumbItem {
                    label: ctx.stage_name.clone(),
                    href: Some(format!(
                        "/projects/{}/stages/{}",
                        ctx.project_id, ctx.stage_id
                    )),
                },
                BreadcrumbItem {
                    label: ctx.phase_name.clone(),
                    href: Some(format!(
                        "/projects/{}/stages/{}?phase={}",
                        ctx.project_id, ctx.stage_id, ctx.phase_number
                    )),
                },
                BreadcrumbItem {
                    label: ctx.module_name.clone(),
                    href: Some(format!(
                        "/projects/{}/stages/{}?phase={}",
                        ctx.project_id, ctx.stage_id, ctx.phase_number
                    )),
                },
                BreadcrumbItem {
                    label: ctx.workflow_name.clone(),
                    href: None,
                },
                BreadcrumbItem {
                    label: "Tickets".to_string(),
                    href: None,
                },
            ]);
        }
    });

    // Deep-link ?ticket=<uuid>
    let editing_ticket_id = RwSignal::new(None::<Uuid>);
    let deep_link_handled = RwSignal::new(false);
    Effect::new(move |_| {
        if deep_link_handled.get() {
            return;
        }
        if let Some(tid) = query
            .get()
            .get("ticket")
            .and_then(|s| Uuid::parse_str(&s).ok())
            && ctx_res.get().is_some_and(|r| r.is_ok())
        {
            editing_ticket_id.set(Some(tid));
            deep_link_handled.set(true);
        }
    });

    let strip_ticket_query = move || {
        #[cfg(target_arch = "wasm32")]
        if let Some(win) = web_sys::window() {
            if let (Ok(path), Ok(hist)) = (win.location().pathname(), win.history()) {
                let _ = hist.replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(&path));
            }
        }
    };

    // Modals & UI state
    let create_open = RwSignal::new(false);
    let tag_manager_open = RwSignal::new(false);
    let delete_target = RwSignal::new(None::<(TicketDto, usize)>);
    let dragged_ticket_id = RwSignal::new(None::<Uuid>);
    let drag_over_col = RwSignal::new(None::<TicketStatus>);
    let drag_depths = RwSignal::new(HashMap::<TicketStatus, i32>::new());
    let optimistic_statuses = RwSignal::new(HashMap::<Uuid, TicketStatus>::new());
    let collapsed_subtasks = RwSignal::new(HashSet::<Uuid>::new());
    let lightbox_src = RwSignal::new(None::<String>);
    let last_ctx = RwSignal::new(None::<WorkflowContextDto>);

    Effect::new(move |_| {
        if let Some(Ok(ctx)) = ctx_res.get() {
            last_ctx.set(Some(ctx));
            optimistic_statuses.update(|m| m.clear());
        }
    });

    let all_tickets_memo = Memo::new(move |_| {
        let Some(ctx) = last_ctx.get() else {
            return Vec::<TicketDto>::new();
        };
        let overrides = optimistic_statuses.get();
        let now_utc = Utc::now();
        ctx.tickets
            .into_iter()
            .map(|mut t| {
                if let Some(&st) = overrides.get(&t.ticket_id) {
                    t.status = st;
                    match st {
                        TicketStatus::Finished => {
                            if t.actual_start_at.is_none() {
                                t.actual_start_at = Some(now_utc);
                            }
                            if t.actual_end_at.is_none() {
                                t.actual_end_at = Some(now_utc);
                            }
                        }
                        TicketStatus::InProgress => {
                            if t.actual_start_at.is_none() {
                                t.actual_start_at = Some(now_utc);
                            }
                            t.actual_end_at = None;
                        }
                        TicketStatus::Pending => {
                            t.actual_end_at = None;
                        }
                    }
                }
                t
            })
            .collect()
    });
    let members_sig = Signal::derive(move || {
        last_ctx
            .get()
            .map(|c| c.project_members)
            .unwrap_or_default()
    });
    let tags_sig = Signal::derive(move || tags_res.get().unwrap_or_default());
    let issues_sig = Signal::derive(move || issues_res.get().unwrap_or_default());

    let move_ticket_to_status = move |tid: Uuid, next_status: TicketStatus| {
        if read_only() {
            return;
        }
        // Optimistically move card immediately (0ms, zero board flash)
        optimistic_statuses.update(|m| {
            m.insert(tid, next_status);
        });
        leptos::task::spawn_local(async move {
            match update_ticket_status_fn(tid, next_status).await {
                Ok(()) => reload.update(|n| *n += 1),
                Err(e) => {
                    optimistic_statuses.update(|m| {
                        m.remove(&tid);
                    });
                    toast.error("Move Failed", e.to_string());
                }
            }
        });
    };

    view! {
        <AppShell>
            <Transition fallback=|| view! {
                <div class="space-y-6">
                    <Skeleton class="h-10 w-64" />
                    <div class="grid grid-cols-1 gap-5 lg:grid-cols-3">
                        <Skeleton class="h-[460px] w-full rounded-lg" />
                        <Skeleton class="h-[460px] w-full rounded-lg" />
                        <Skeleton class="h-[460px] w-full rounded-lg" />
                    </div>
                </div>
            }>
                {move || match ctx_res.get() {
                    None => view! {
                        <div class="grid grid-cols-1 gap-5 lg:grid-cols-3">
                            <Skeleton class="h-[460px] w-full rounded-lg" />
                            <Skeleton class="h-[460px] w-full rounded-lg" />
                            <Skeleton class="h-[460px] w-full rounded-lg" />
                        </div>
                    }.into_any(),
                    Some(Err(e)) => view! { <Alert variant=AlertVariant::Destructive>{e.to_string()}</Alert> }.into_any(),
                    Some(Ok(ctx)) => {
                        let back_href = format!("/projects/{}/stages/{}", ctx.project_id, ctx.stage_id);
                        let overrides = optimistic_statuses.get();
                        let now_utc = Utc::now();
                        let all_tickets: Vec<TicketDto> = ctx
                            .tickets
                            .iter()
                            .cloned()
                            .map(|mut t| {
                                if let Some(&st) = overrides.get(&t.ticket_id) {
                                    t.status = st;
                                    match st {
                                        TicketStatus::Finished => {
                                            if t.actual_start_at.is_none() {
                                                t.actual_start_at = Some(now_utc);
                                            }
                                            if t.actual_end_at.is_none() {
                                                t.actual_end_at = Some(now_utc);
                                            }
                                        }
                                        TicketStatus::InProgress => {
                                            if t.actual_start_at.is_none() {
                                                t.actual_start_at = Some(now_utc);
                                            }
                                            t.actual_end_at = None;
                                        }
                                        TicketStatus::Pending => {
                                            t.actual_end_at = None;
                                        }
                                    }
                                }
                                t
                            })
                            .collect();
                        let top_tickets: Vec<TicketDto> = all_tickets
                            .iter()
                            .filter(|t| t.parent_id.is_none())
                            .cloned()
                            .collect();
                        let mut subtasks_by_parent: HashMap<Uuid, Vec<TicketDto>> = HashMap::new();
                        for t in &all_tickets {
                            if let Some(pid) = t.parent_id {
                                subtasks_by_parent.entry(pid).or_default().push(t.clone());
                            }
                        }
                        let subtasks_stored = StoredValue::new(subtasks_by_parent);
                        let members_stored = StoredValue::new(ctx.project_members.clone());
                        let wfid = ctx.workflow_id;

                        view! {
                            <div class="space-y-6">
                                <BackLink href=back_href />

                                <PageHeader class="items-end">
                                    <div>
                                        <PageTitle>{ctx.workflow_name.clone()}</PageTitle>
                                        <PageSubtitle>"Organize and track tickets across workflow stages."</PageSubtitle>
                                    </div>
                                    <Show when=move || !read_only()>
                                        <div class="flex items-center gap-2">
                                            <Button
                                                variant=ButtonVariant::Outline
                                                attr:r#type="button"
                                                on:click=move |_| tag_manager_open.set(true)
                                            >
                                                <Icon icon=i::LuTag width="15" height="15" />
                                                <span>"Tags"</span>
                                            </Button>
                                            <Button
                                                attr:r#type="button"
                                                on:click=move |_| create_open.set(true)
                                            >
                                                <Icon icon=i::LuPlus width="15" height="15" />
                                                <span>"New Ticket"</span>
                                            </Button>
                                        </div>
                                    </Show>
                                </PageHeader>

                                // 3-column Kanban board
                                <div class="grid grid-cols-1 gap-5 lg:grid-cols-3">
                                    {[
                                        (TicketStatus::Pending, "Pending", "bg-yellow-500"),
                                        (TicketStatus::InProgress, "In Progress", "bg-brand-600"),
                                        (TicketStatus::Finished, "Finished", "bg-green-500"),
                                    ].into_iter().map(|(col_status, col_title, dot_cls)| {
                                        let col_items: Vec<TicketDto> = top_tickets
                                            .iter()
                                            .filter(|t| t.status == col_status)
                                            .cloned()
                                            .collect();
                                        let col_count = col_items.len();
                                        let is_drop_target = move || {
                                            dragged_ticket_id.get().is_some()
                                                && drag_over_col.get() == Some(col_status)
                                        };

                                        view! {
                                            <div
                                                class=move || cn(
                                                    "flex flex-col rounded-lg border bg-neutral-surface-subtle min-h-[460px] transition-all duration-150",
                                                    if is_drop_target() {
                                                        "border-brand-500 ring-2 ring-brand-200/80 bg-brand-10/60"
                                                    } else {
                                                        "border-brand-100"
                                                    }
                                                )
                                                on:dragenter=move |ev| {
                                                    if !read_only() {
                                                        ev.prevent_default();
                                                        drag_depths.update(|m| {
                                                            *m.entry(col_status).or_insert(0) += 1;
                                                        });
                                                        if drag_over_col.get_untracked() != Some(col_status) {
                                                            drag_over_col.set(Some(col_status));
                                                        }
                                                    }
                                                }
                                                on:dragover=move |ev| {
                                                    if !read_only() {
                                                        ev.prevent_default();
                                                        if drag_over_col.get_untracked() != Some(col_status) {
                                                            drag_over_col.set(Some(col_status));
                                                        }
                                                    }
                                                }
                                                on:dragleave=move |_| {
                                                    let mut remaining = 0;
                                                    drag_depths.update(|m| {
                                                        let entry = m.entry(col_status).or_insert(0);
                                                        *entry = (*entry - 1).max(0);
                                                        remaining = *entry;
                                                    });
                                                    if remaining == 0 && drag_over_col.get_untracked() == Some(col_status) {
                                                        drag_over_col.set(None);
                                                    }
                                                }
                                                on:drop=move |ev| {
                                                    ev.prevent_default();
                                                    drag_depths.update(|m| m.clear());
                                                    drag_over_col.set(None);
                                                    if let Some(tid) = dragged_ticket_id.get_untracked() {
                                                        dragged_ticket_id.set(None);
                                                        move_ticket_to_status(tid, col_status);
                                                    }
                                                }
                                            >
                                                <CardHeader class="px-4 py-3 bg-neutral-surface rounded-t-lg">
                                                    <div class="flex items-center gap-2">
                                                        <span class=format!("h-2.5 w-2.5 rounded-full {dot_cls}")></span>
                                                        <h3 class="text-sm font-semibold text-foreground">{col_title}</h3>
                                                    </div>
                                                    <Badge variant=BadgeVariant::Muted>{col_count}</Badge>
                                                </CardHeader>

                                                <div class="flex-1 p-3 space-y-3">
                                                    {if col_items.is_empty() {
                                                        view! {
                                                            <Empty class="h-36 bg-transparent py-0">
                                                                <EmptyDescription>"Drop tickets here"</EmptyDescription>
                                                            </Empty>
                                                        }.into_any()
                                                    } else {
                                                        col_items.into_iter().map(|ticket| {
                                                            let subs = subtasks_stored
                                                                .with_value(|m| m.get(&ticket.ticket_id).cloned().unwrap_or_default());
                                                            let sub_len = subs.len();
                                                            let tid = ticket.ticket_id;
                                                            let is_expanded = move || !collapsed_subtasks.get().contains(&tid);

                                                            view! {
                                                                <div class="space-y-1.5">
                                                                    <KanbanTicketCard
                                                                        ticket=ticket.clone()
                                                                        is_subtask=false
                                                                        subtask_count=sub_len
                                                                        subtasks_expanded=Signal::derive(is_expanded)
                                                                        read_only=Signal::derive(read_only)
                                                                        on_toggle_subtasks=Callback::new(move |()| {
                                                                            collapsed_subtasks.update(|s| {
                                                                                if !s.remove(&tid) { s.insert(tid); }
                                                                            });
                                                                        })
                                                                        on_drag_start=Callback::new(move |id| dragged_ticket_id.set(Some(id)))
                                                                        on_drag_end=Callback::new(move |()| {
                                                                            dragged_ticket_id.set(None);
                                                                            drag_over_col.set(None);
                                                                            drag_depths.update(|m| m.clear());
                                                                        })
                                                                        is_dragging=Signal::derive(move || dragged_ticket_id.get() == Some(tid))
                                                                        on_select=Callback::new(move |id| {
                                                                            strip_ticket_query();
                                                                            editing_ticket_id.set(Some(id));
                                                                        })
                                                                        on_delete=Callback::new(move |t| delete_target.set(Some((t, sub_len))))
                                                                    />
                                                                    <Show when=move || (sub_len > 0) && is_expanded()>
                                                                        <div class="ml-4 pl-3 border-l-2 border-brand-200 space-y-1.5">
                                                                            {subs.iter().map(|st| {
                                                                                let st_id = st.ticket_id;
                                                                                view! {
                                                                                    <KanbanTicketCard
                                                                                        ticket=st.clone()
                                                                                        is_subtask=true
                                                                                        subtask_count=0
                                                                                        subtasks_expanded=Signal::derive(|| false)
                                                                                        read_only=Signal::derive(read_only)
                                                                                        on_toggle_subtasks=Callback::new(|()| {})
                                                                                        on_drag_start=Callback::new(|_| {})
                                                                                        on_drag_end=Callback::new(|()| {})
                                                                                        is_dragging=Signal::derive(move || dragged_ticket_id.get() == Some(st_id))
                                                                                        on_select=Callback::new(move |id| {
                                                                                            strip_ticket_query();
                                                                                            editing_ticket_id.set(Some(id));
                                                                                        })
                                                                                        on_delete=Callback::new(move |t| delete_target.set(Some((t, 0))))
                                                                                    />
                                                                                }
                                                                            }).collect_view()}
                                                                        </div>
                                                                    </Show>
                                                                </div>
                                                            }
                                                        }).collect_view().into_any()
                                                    }}
                                                </div>
                                            </div>
                                        }
                                    }).collect_view()}
                                </div>

                                // New Ticket Modal
                                <CreateTicketModal
                                    open=Signal::derive(move || create_open.get())
                                    workflow_id=wfid
                                    members=members_stored.get_value()
                                    tags=tags_sig
                                    issues=issues_sig
                                    on_close=Callback::new(move |()| create_open.set(false))
                                    on_created=Callback::new(move |()| {
                                        create_open.set(false);
                                        reload.update(|n| *n += 1);
                                    })
                                />
                            </div>
                        }.into_any()
                    }
                }}
            </Transition>

            // Slide-over Ticket Editor Drawer (kept outside Transition so saves don't remount it)
            <Show when=move || editing_ticket_id.get().is_some()>
                <TicketEditorDrawer
                    ticket_id=Signal::derive(move || editing_ticket_id.get())
                    all_tickets=Signal::derive(move || all_tickets_memo.get())
                    members=members_sig
                    tags=tags_sig
                    issues=issues_sig
                    read_only=Signal::derive(read_only)
                    lightbox_src=lightbox_src
                    on_close=Callback::new(move |()| {
                        editing_ticket_id.set(None);
                        strip_ticket_query();
                    })
                    on_open_ticket=Callback::new(move |id| editing_ticket_id.set(Some(id)))
                    on_saved=Callback::new(move |()| reload.update(|n| *n += 1))
                />
            </Show>

            // Delete Ticket Modal (Cascade vs Promote when subtasks exist)
            <Modal
                open=Signal::derive(move || delete_target.get().is_some())
                on_close=Callback::new(move |()| delete_target.set(None))
                max_width="max-w-md"
            >
                {move || delete_target.get().map(|(ticket, sub_count)| {
                    let tid = ticket.ticket_id;
                    let do_delete = move |mode: DeleteTicketMode| {
                        leptos::task::spawn_local(async move {
                            match delete_ticket_fn(tid, mode).await {
                                Ok(()) => {
                                    toast.delete("Ticket Deleted", "Ticket has been deleted successfully.");
                                    delete_target.set(None);
                                    if editing_ticket_id.get_untracked() == Some(tid) {
                                        editing_ticket_id.set(None);
                                    }
                                    reload.update(|n| *n += 1);
                                }
                                Err(e) => toast.error("Delete Failed", e.to_string()),
                            }
                        });
                    };
                    view! {
                        <div>
                            <DialogTitle>"Delete Ticket?"</DialogTitle>
                            <DialogDescription class="mt-2 text-sm">
                                {if sub_count > 0 {
                                    format!("{} has {} subtask(s). What should happen to them?", ticket.name, sub_count)
                                } else {
                                    format!("Are you sure you want to delete {}? This action cannot be undone.", ticket.name)
                                }}
                            </DialogDescription>
                            <DialogFooter class="flex-wrap">
                                <Button
                                    variant=ButtonVariant::Outline
                                    attr:r#type="button"
                                    on:click=move |_| delete_target.set(None)
                                >"Cancel"</Button>
                                {(sub_count > 0).then(|| view! {
                                    <Button
                                        variant=ButtonVariant::Secondary
                                        attr:r#type="button"
                                        on:click=move |_| do_delete(DeleteTicketMode::Promote)
                                    >
                                        "Promote subtasks to tickets"
                                    </Button>
                                })}
                                <Button
                                    variant=ButtonVariant::Destructive
                                    attr:r#type="button"
                                    on:click=move |_| do_delete(DeleteTicketMode::Cascade)
                                >
                                    {if sub_count > 0 { "Cascade delete (subtasks too)" } else { "Delete" }}
                                </Button>
                            </DialogFooter>
                        </div>
                    }
                })}
            </Modal>

            // Tag Manager Modal
            <TagManagerModal
                open=Signal::derive(move || tag_manager_open.get())
                tags=Signal::derive(move || tags_res.get().unwrap_or_default())
                on_close=Callback::new(move |()| tag_manager_open.set(false))
                on_changed=Callback::new(move |()| {
                    tags_reload.update(|n| *n += 1);
                    reload.update(|n| *n += 1);
                })
            />

            <ImageLightbox src=lightbox_src />
        </AppShell>
    }
}

#[component]
fn KanbanTicketCard(
    ticket: TicketDto,
    is_subtask: bool,
    subtask_count: usize,
    subtasks_expanded: Signal<bool>,
    read_only: Signal<bool>,
    on_toggle_subtasks: Callback<()>,
    on_drag_start: Callback<Uuid>,
    on_drag_end: Callback<()>,
    is_dragging: Signal<bool>,
    on_select: Callback<Uuid>,
    on_delete: Callback<TicketDto>,
) -> impl IntoView {
    let today = Utc::now().date_naive();
    let end_date = ticket.plan_end_at.date_naive();
    let is_completed = ticket.status == TicketStatus::Finished || ticket.actual_end_at.is_some();
    let is_overdue = !is_completed && end_date < today;
    let is_late = ticket
        .actual_end_at
        .is_some_and(|ae| ae.date_naive() > end_date);

    let stripe_cls = if is_overdue {
        "bg-red-500"
    } else if is_late {
        "bg-orange-500"
    } else if ticket.status == TicketStatus::InProgress {
        "bg-brand-500"
    } else {
        "bg-transparent"
    };

    let code = if is_subtask {
        "SUBTASK".to_string()
    } else {
        ticket_code(ticket.ticket_id)
    };
    let (sub_status_label, sub_status_variant) = match ticket.status {
        TicketStatus::Finished => ("Done", BadgeVariant::Success),
        TicketStatus::InProgress => ("In Progress", BadgeVariant::Warning),
        TicketStatus::Pending => ("Pending", BadgeVariant::Muted),
    };
    let tid = ticket.ticket_id;
    let t_del = StoredValue::new(ticket.clone());

    view! {
        <div
            draggable=move || (!read_only.get() && !is_subtask).to_string()
            class=move || cn(
                "group relative flex overflow-hidden rounded-lg border border-border bg-neutral-surface shadow-xs hover:border-brand-300 hover:shadow-sm transition-all duration-150 cursor-pointer",
                if is_dragging.get() { "opacity-45 scale-[0.98] ring-2 ring-brand-300" } else { "" }
            )
            on:dragstart=move |ev| {
                if is_subtask || read_only.get_untracked() {
                    ev.prevent_default();
                    return;
                }
                on_drag_start.run(tid);
            }
            on:dragend=move |_| {
                if !is_subtask {
                    on_drag_end.run(());
                }
            }
            on:click=move |_| on_select.run(tid)
        >
            <div class=format!("w-1 shrink-0 {stripe_cls}")></div>
            <div class="flex-1 p-3.5 space-y-2.5 min-w-0">
                <div class="flex items-center justify-between gap-2">
                    <div class="flex items-center gap-1.5 flex-wrap">
                        <span class="font-mono text-[10px] font-semibold text-muted-foreground">{code}</span>
                        {is_subtask.then(|| view! {
                            <Badge variant=sub_status_variant size=BadgeSize::Sm class="rounded px-1.5 text-[9px] font-semibold">
                                {sub_status_label}
                            </Badge>
                        })}
                        {is_overdue.then(|| view! {
                            <Badge variant=BadgeVariant::Destructive size=BadgeSize::Sm class="rounded px-1.5 text-[9px] font-bold uppercase">"OVERDUE"</Badge>
                        })}
                        {(!is_overdue && is_late).then(|| view! {
                            <Badge variant=BadgeVariant::Warning size=BadgeSize::Sm class="rounded px-1.5 text-[9px] font-bold uppercase">"LATE"</Badge>
                        })}
                    </div>
                    <Show when=move || !read_only.get()>
                        <Button
                            variant=ButtonVariant::Ghost
                            size=ButtonSize::IconXs
                            class="opacity-0 group-hover:opacity-100 text-muted-foreground hover:bg-red-50 hover:text-destructive transition-opacity"
                            attr:r#type="button"
                            attr:aria-label="Delete ticket"
                            on:click=move |ev| {
                                ev.stop_propagation();
                                on_delete.run(t_del.get_value());
                            }
                        >
                            <Icon icon=i::LuX width="13" height="13" />
                        </Button>
                    </Show>
                </div>

                <p class="text-sm font-medium text-foreground leading-snug">{ticket.name.clone()}</p>

                {(!ticket.tags.is_empty()).then(|| view! {
                    <div class="flex flex-wrap gap-1">
                        {ticket.tags.iter().map(|tag| view! {
                            <TagBadge name=tag.name.clone() color=tag.color.clone() />
                        }).collect_view()}
                    </div>
                })}

                <div class="flex items-center justify-between gap-2 pt-1">
                    <div class="flex items-center gap-2 text-[11px] text-muted-foreground">
                        <span>{format_date_short(ticket.plan_end_at)}</span>
                        {(subtask_count > 0).then(|| view! {
                            <button
                                type="button"
                                title=move || if subtasks_expanded.get() { "Collapse subtasks" } else { "Expand subtasks" }
                                aria-label=move || if subtasks_expanded.get() { "Collapse subtasks" } else { "Expand subtasks" }
                                class="inline-flex items-center gap-0.5 rounded bg-muted px-1.5 py-0.5 text-[10px] font-medium hover:bg-brand-50 hover:text-brand-600 cursor-pointer"
                                on:click=move |ev| {
                                    ev.stop_propagation();
                                    on_toggle_subtasks.run(());
                                }
                            >
                                {move || if subtasks_expanded.get() {
                                    view! { <Icon icon=i::LuChevronDown width="11" height="11" /> }.into_any()
                                } else {
                                    view! { <Icon icon=i::LuChevronRight width="11" height="11" /> }.into_any()
                                }}
                                <span>{subtask_count}</span>
                            </button>
                        })}
                    </div>

                    // Bug Fix #5: Display TicketAssigned avatars directly on TicketCard
                    <div class="flex items-center -space-x-1">
                        {ticket.assignees.iter().take(3).map(|a| {
                            let full = a.full_name();
                            let bg = avatar_color(&a.profile_id.to_string());
                            view! {
                                <span
                                    title=full.clone()
                                    class="inline-flex h-6 w-6 items-center justify-center rounded-full text-[10px] font-semibold text-ink ring-2 ring-neutral-surface shadow-2xs"
                                    style=format!("background-color: {bg};")
                                >
                                    {get_initials(&full)}
                                </span>
                            }
                        }).collect_view()}
                    </div>
                </div>
            </div>
        </div>
    }
}

#[component]
fn CreateTicketModal(
    open: Signal<bool>,
    workflow_id: Uuid,
    members: Vec<TicketAssigneeDto>,
    tags: Signal<Vec<TagDto>>,
    issues: Signal<Vec<IssueDto>>,
    on_close: Callback<()>,
    on_created: Callback<()>,
) -> impl IntoView {
    let toast = use_toast();
    let name = RwSignal::new(String::new());
    let desc = RwSignal::new(String::new());
    let assignees = RwSignal::new(HashSet::<Uuid>::new());
    let watcher_id = RwSignal::new(String::new());
    let tag_ids = RwSignal::new(HashSet::<Uuid>::new());
    let plan_start = RwSignal::new(String::new());
    let plan_end = RwSignal::new(String::new());
    let api_method = RwSignal::new("GET".to_string());
    let api_route = RwSignal::new(String::new());
    let issue_id = RwSignal::new(String::new());
    let files = RwSignal::new_local(Vec::<(web_sys::File, Option<String>)>::new());
    let dirty = RwSignal::new(false);
    let discard_open = RwSignal::new(false);
    let errors = RwSignal::new(HashMap::<String, String>::new());
    let submitting = RwSignal::new(false);

    let mark_dirty = Callback::new(move |_: String| dirty.set(true));
    let field_err = move |k: &'static str| Signal::derive(move || errors.get().get(k).cloned());
    let has_err = move |k: &'static str| Signal::derive(move || errors.get().contains_key(k));

    let clear_files = move || {
        files.with_untracked(|list| {
            for (_, u) in list {
                if let Some(url) = u {
                    revoke_object_url(url);
                }
            }
        });
        files.set(vec![]);
    };
    on_cleanup(clear_files);

    Effect::new(move |_| {
        if open.get() {
            name.set(String::new());
            desc.set(String::new());
            assignees.set(HashSet::new());
            watcher_id.set(String::new());
            tag_ids.set(HashSet::new());
            plan_start.set(String::new());
            plan_end.set(String::new());
            api_method.set("GET".to_string());
            api_route.set(String::new());
            issue_id.set(String::new());
            clear_files();
            dirty.set(false);
            errors.set(HashMap::new());
        }
    });

    let has_api_tag = move || {
        let sel = tag_ids.get();
        tags.get()
            .iter()
            .any(|t| sel.contains(&t.tag_id) && t.name.eq_ignore_ascii_case("api"))
    };

    let request_close = Callback::new(move |()| {
        if dirty.get_untracked() && !submitting.get_untracked() {
            discard_open.set(true);
        } else {
            clear_files();
            on_close.run(());
        }
    });

    let on_submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let ps = from_datetime_local_input(&plan_start.get_untracked());
        let pe = from_datetime_local_input(&plan_end.get_untracked());
        let mut errs = HashMap::new();
        if pe.is_none() {
            errs.insert("plan_end_at".into(), "Plan End Date is required".into());
        }
        if let (Some(s), Some(e)) = (ps, pe)
            && s > e
        {
            errs.insert("plan_start_at".into(), "Start must be before End".into());
            errs.insert("plan_end_at".into(), "End must be after Start".into());
        }
        if !errs.is_empty() {
            errors.set(errs);
            return;
        }

        let is_api = has_api_tag();
        let method = if is_api {
            api_method.get_untracked().parse::<ApiMethod>().ok()
        } else {
            None
        };
        let route = if is_api {
            Some(api_route.get_untracked())
        } else {
            None
        };

        let pre = TicketCreateInput {
            workflow_id,
            name: name.get_untracked(),
            description: Some(desc.get_untracked()),
            assignee_ids: assignees.get_untracked().into_iter().collect(),
            watcher_id: Uuid::parse_str(&watcher_id.get_untracked()).ok(),
            tag_ids: tag_ids.get_untracked().into_iter().collect(),
            plan_start_at: ps,
            plan_end_at: pe.unwrap(),
            api_method: method,
            api_route: route,
            issue_id: Uuid::parse_str(&issue_id.get_untracked()).ok(),
            image_urls: vec![],
        };
        if let Err(rep) = pre.validate() {
            errors.set(field_validation_errors(&rep));
            return;
        }
        errors.set(HashMap::new());
        submitting.set(true);

        let tname = pre.name.clone();
        let pending_files: Vec<web_sys::File> =
            files.get_untracked().into_iter().map(|(f, _)| f).collect();
        let tid = toast.loading(
            "Creating Ticket",
            "Please wait while your ticket is being created...",
        );

        leptos::task::spawn_local(async move {
            let image_urls = if !pending_files.is_empty() {
                match upload_image_files(&pending_files, "tickets").await {
                    Ok(res) => res.urls,
                    Err(_) => {
                        toast.dismiss(tid);
                        toast.error(
                            "Upload Failed",
                            "Your images could not be uploaded. The ticket was not created.",
                        );
                        submitting.set(false);
                        return;
                    }
                }
            } else {
                vec![]
            };

            let mut final_input = pre;
            final_input.image_urls = image_urls;
            let res = create_ticket_fn(final_input).await;
            toast.dismiss(tid);
            match res {
                Ok(_) => {
                    toast.success(
                        "Ticket Created",
                        format!("\"{tname}\" has been created successfully."),
                    );
                    clear_files();
                    on_created.run(());
                }
                Err(e) => toast.error("Creation Failed", e.to_string()),
            }
            submitting.set(false);
        });
    };

    let members_stored = StoredValue::new(members);

    view! {
        <Modal open=open on_close=request_close max_width="max-w-xl">
            <div>
                <DialogTitle>"New Ticket"</DialogTitle>
                <DialogDescription class="text-sm">"Create a new ticket for the board."</DialogDescription>
                <form on:submit=on_submit class="mt-4 space-y-4" novalidate>
                    <FormField label="Ticket Name" required=true error=field_err("name")>
                        <Input
                            value=name
                            placeholder="e.g., Update Landing Page Hero"
                            has_error=has_err("name")
                            on_input_cb=mark_dirty
                            attr:maxlength="50"
                        />
                    </FormField>

                    <FormField label="Description">
                        <Textarea
                            value=desc
                            rows=3
                            placeholder="Provide detailed information about this ticket..."
                            on_input_cb=mark_dirty
                            attr:maxlength="360"
                        />
                    </FormField>

                    <div class="grid grid-cols-1 sm:grid-cols-2 gap-4">
                        <div>
                            <Label>"Assigned To"</Label>
                            <div class="max-h-28 overflow-y-auto rounded-md border border-input p-2 space-y-1">
                                {members_stored.get_value().into_iter().map(|m| {
                                    let pid = m.profile_id;
                                    view! {
                                        <label class="flex items-center gap-2 text-xs cursor-pointer">
                                            <input
                                                type="checkbox"
                                                prop:checked=move || assignees.get().contains(&pid)
                                                on:change=move |_| {
                                                    dirty.set(true);
                                                    assignees.update(|s| { if !s.remove(&pid) { s.insert(pid); } });
                                                }
                                            />
                                            <span>{m.full_name()}</span>
                                        </label>
                                    }
                                }).collect_view()}
                            </div>
                        </div>
                        <FormField label="Watcher">
                            <SelectNative value=watcher_id on_change_cb=mark_dirty>
                                <option value="">"None"</option>
                                {members_stored.get_value().into_iter().map(|m| view! {
                                    <option value=m.profile_id.to_string()>{m.full_name()}</option>
                                }).collect_view()}
                            </SelectNative>
                        </FormField>
                    </div>

                    <div>
                        <Label>"Tags"</Label>
                        <div class="flex flex-wrap gap-1.5">
                            {move || tags.get().into_iter().map(|tag| {
                                let tid = tag.tag_id;
                                let selected = move || tag_ids.get().contains(&tid);
                                view! {
                                    <button
                                        type="button"
                                        class=move || format!(
                                            "rounded-full border px-2.5 py-0.5 text-xs font-medium cursor-pointer transition-all {}",
                                            if selected() { "border-brand-600 bg-brand-50 text-brand-600" } else { "border-input text-muted-foreground hover:bg-muted" }
                                        )
                                        on:click=move |_| {
                                            dirty.set(true);
                                            tag_ids.update(|s| { if !s.remove(&tid) { s.insert(tid); } });
                                        }
                                    >
                                        {tag.name}
                                    </button>
                                }
                            }).collect_view()}
                        </div>
                    </div>

                    <Show when=has_api_tag>
                        <div class="rounded-md border border-brand-100 bg-brand-10 p-3 space-y-2">
                            <p class="text-xs font-semibold text-brand-600">"API Details"</p>
                            <div class="grid grid-cols-3 gap-2">
                                <SelectNative value=api_method class="py-1.5 text-xs font-mono">
                                    <option value="GET">"GET"</option>
                                    <option value="POST">"POST"</option>
                                    <option value="PUT">"PUT"</option>
                                    <option value="DELETE">"DELETE"</option>
                                </SelectNative>
                                <Input
                                    value=api_route
                                    placeholder="/api/v1/resource"
                                    class="col-span-2 py-1.5 text-xs font-mono"
                                />
                            </div>
                        </div>
                    </Show>

                    <div class="grid grid-cols-1 sm:grid-cols-2 gap-4">
                        <FormField label="Planned Start" error=field_err("plan_start_at")>
                            <Input
                                value=plan_start
                                r#type="datetime-local"
                                has_error=has_err("plan_start_at")
                                on_input_cb=mark_dirty
                            />
                        </FormField>
                        <FormField label="Plan End" required=true error=field_err("plan_end_at")>
                            <Input
                                value=plan_end
                                r#type="datetime-local"
                                has_error=has_err("plan_end_at")
                                on_input_cb=mark_dirty
                            />
                        </FormField>
                    </div>

                    <FormField label="Linked Issue">
                        <SelectNative value=issue_id on_change_cb=mark_dirty>
                            <option value="">"Link an issue..."</option>
                            {move || issues.get().into_iter().filter(|x| x.status == IssueStatus::Unlinked).map(|x| view! {
                                <option value=x.issue_id.to_string()>{x.name}</option>
                            }).collect_view()}
                        </SelectNative>
                    </FormField>

                    <div>
                        <Label>"Attachment (jpg, png · Max 5MB)"</Label>
                        <label class="inline-flex items-center gap-2 rounded-md border border-dashed border-input px-3 py-2 text-xs text-muted-foreground hover:bg-muted cursor-pointer">
                            <Icon icon=i::LuPaperclip width="14" height="14" />
                            <span>
                                {move || {
                                    let n = files.get().len();
                                    if n == 0 { "Click to attach images...".to_string() } else { format!("{n} file(s) selected") }
                                }}
                            </span>
                            <input
                                type="file"
                                accept="image/jpeg,image/png"
                                multiple
                                class="hidden"
                                on:change=move |ev| {
                                    #[cfg(target_arch = "wasm32")]
                                    {
                                        use wasm_bindgen::JsCast;
                                        if let Some(inp) = ev.target().and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok()) {
                                            if let Some(fl) = inp.files() {
                                                for idx in 0..fl.length() {
                                                    if let Some(f) = fl.get(idx) {
                                                        if f.size() > crate::ui::MAX_IMAGE_BYTES {
                                                            toast.error("File Too Large", format!("\"{}\" must be under 5MB.", f.name()));
                                                            continue;
                                                        }
                                                        let u = create_file_object_url(&f);
                                                        dirty.set(true);
                                                        files.update(|list| list.push((f, u)));
                                                    }
                                                }
                                            }
                                            inp.set_value("");
                                        }
                                    }
                                    #[cfg(not(target_arch = "wasm32"))]
                                    { let _ = ev; }
                                }
                            />
                        </label>
                    </div>

                    <DialogFooter class="mt-2">
                        <Button variant=ButtonVariant::Outline attr:r#type="button" on:click=move |_| request_close.run(())>"Cancel"</Button>
                        <Button attr:r#type="submit" attr:disabled=move || submitting.get()>
                            {move || if submitting.get() { "Creating..." } else { "Create Ticket" }}
                        </Button>
                    </DialogFooter>
                </form>
            </div>
        </Modal>

        <ConfirmationModal
            open=Signal::derive(move || discard_open.get())
            title="Discard Unsaved Ticket?"
            description="You have unsaved information in this ticket. Are you sure you want to discard your changes?"
            cancel_label="Keep Editing"
            confirm_label="Discard Changes"
            destructive=true
            on_cancel=Callback::new(move |()| discard_open.set(false))
            on_confirm=Callback::new(move |()| {
                discard_open.set(false);
                clear_files();
                on_close.run(());
            })
        />
    }
}

/// Right slide-over `w-160` TicketEditor drawer (reactive signals so saves do not remount it).
#[component]
fn TicketEditorDrawer(
    ticket_id: Signal<Option<Uuid>>,
    all_tickets: Signal<Vec<TicketDto>>,
    members: Signal<Vec<TicketAssigneeDto>>,
    tags: Signal<Vec<TagDto>>,
    issues: Signal<Vec<IssueDto>>,
    read_only: Signal<bool>,
    lightbox_src: RwSignal<Option<String>>,
    on_close: Callback<()>,
    on_open_ticket: Callback<Uuid>,
    on_saved: Callback<()>,
) -> impl IntoView {
    let toast = use_toast();
    let always_disabled = Signal::derive(|| true);

    let current_ticket = Memo::new(move |_| {
        let id = ticket_id.get()?;
        all_tickets.get().into_iter().find(|t| t.ticket_id == id)
    });

    let name = RwSignal::new(String::new());
    let status_str = RwSignal::new(TicketStatus::Pending.as_str().to_string());
    let desc = RwSignal::new(String::new());
    let assignee_ids = RwSignal::new(HashSet::<Uuid>::new());
    let watcher_id = RwSignal::new(String::new());
    let tag_ids = RwSignal::new(HashSet::<Uuid>::new());
    let plan_start = RwSignal::new(String::new());
    let plan_end = RwSignal::new(String::new());
    let actual_start_display = RwSignal::new("Not started yet".to_string());
    let actual_end_display = RwSignal::new("Not finished yet".to_string());
    let api_method = RwSignal::new("GET".to_string());
    let api_route = RwSignal::new(String::new());
    let issue_id = RwSignal::new(String::new());
    let saving = RwSignal::new(false);

    let act_reload = RwSignal::new(0u32);
    let activity_res = Resource::new(
        move || (ticket_id.get(), act_reload.get()),
        |(maybe_id, _)| async move {
            match maybe_id {
                Some(id) => get_ticket_activity_fn(id).await,
                None => Err(ServerFnError::new("No ticket selected")),
            }
        },
    );

    let act_tab = RwSignal::new("all");
    let comment_text = RwSignal::new(String::new());
    let comment_files = RwSignal::new_local(Vec::<(web_sys::File, String, Option<String>)>::new());
    let posting_comment = RwSignal::new(false);

    let clear_comment_files = move || {
        comment_files.with_untracked(|list| {
            for (_, _, u) in list {
                if let Some(url) = u {
                    revoke_object_url(url);
                }
            }
        });
        comment_files.set(vec![]);
    };
    on_cleanup(clear_comment_files);

    // Subtask picker modal
    let subtask_picker_open = RwSignal::new(false);
    let subtask_search = RwSignal::new(String::new());

    // Close drawer on Escape when no nested modal/lightbox is open
    let _esc = window_event_listener(leptos::ev::keydown, move |ev| {
        if ev.key() == "Escape"
            && !subtask_picker_open.get_untracked()
            && lightbox_src.get_untracked().is_none()
        {
            on_close.run(());
        }
    });

    // Sync editable fields only when opening a different ticket; always refresh server-computed timestamps
    let synced_ticket_id = RwSignal::new(None::<Uuid>);
    Effect::new(move |_| {
        let Some(ticket) = current_ticket.get() else {
            return;
        };
        actual_start_display.set(
            ticket
                .actual_start_at
                .map(format_datetime_readable)
                .unwrap_or_else(|| "Not started yet".into()),
        );
        actual_end_display.set(
            ticket
                .actual_end_at
                .map(format_datetime_readable)
                .unwrap_or_else(|| "Not finished yet".into()),
        );

        let prev_id = synced_ticket_id.get_untracked();
        if prev_id != Some(ticket.ticket_id) {
            name.set(ticket.name.clone());
            status_str.set(ticket.status.as_str().to_string());
            desc.set(ticket.description.clone().unwrap_or_default());
            assignee_ids.set(
                ticket
                    .assignees
                    .iter()
                    .map(|a| a.profile_id)
                    .collect::<HashSet<_>>(),
            );
            watcher_id.set(
                ticket
                    .watcher_id
                    .map(|id| id.to_string())
                    .unwrap_or_default(),
            );
            tag_ids.set(ticket.tags.iter().map(|t| t.tag_id).collect::<HashSet<_>>());
            plan_start.set(to_datetime_local_input(ticket.plan_start_at));
            plan_end.set(to_datetime_local_input(Some(ticket.plan_end_at)));
            api_method.set(
                ticket
                    .api_method
                    .map(|m| m.as_str().to_string())
                    .unwrap_or_else(|| "GET".to_string()),
            );
            api_route.set(ticket.api_route.clone().unwrap_or_default());
            issue_id.set(ticket.issue_id.map(|id| id.to_string()).unwrap_or_default());
            if prev_id.is_some() {
                comment_text.set(String::new());
                clear_comment_files();
            }
            synced_ticket_id.set(Some(ticket.ticket_id));
        }
    });

    let has_api_tag = move || {
        let sel = tag_ids.get();
        tags.get()
            .iter()
            .any(|t| sel.contains(&t.tag_id) && t.name.eq_ignore_ascii_case("api"))
    };

    let on_save = move |_| {
        if read_only.get_untracked() {
            return;
        }
        let Some(ticket) = current_ticket.get_untracked() else {
            return;
        };
        let Some(pe) = from_datetime_local_input(&plan_end.get_untracked()) else {
            toast.error("Save Failed", "Plan End Date is required");
            return;
        };
        let ps = from_datetime_local_input(&plan_start.get_untracked());
        let is_api = has_api_tag();

        let input = TicketUpdateInput {
            ticket_id: ticket.ticket_id,
            name: name.get_untracked(),
            description: Some(desc.get_untracked()),
            status: status_str
                .get_untracked()
                .parse::<TicketStatus>()
                .unwrap_or(ticket.status),
            assignee_ids: assignee_ids.get_untracked().into_iter().collect(),
            watcher_id: Uuid::parse_str(&watcher_id.get_untracked()).ok(),
            tag_ids: tag_ids.get_untracked().into_iter().collect(),
            plan_start_at: ps,
            plan_end_at: pe,
            api_method: if is_api {
                api_method.get_untracked().parse().ok()
            } else {
                None
            },
            api_route: if is_api {
                Some(api_route.get_untracked())
            } else {
                None
            },
            issue_id: Uuid::parse_str(&issue_id.get_untracked()).ok(),
        };
        if let Err(rep) = input.validate() {
            toast.error("Save Failed", domain::first_validation_error(&rep));
            return;
        }
        saving.set(true);
        let tname = input.name.clone();
        leptos::task::spawn_local(async move {
            match update_ticket_fn(input).await {
                Ok(()) => {
                    toast.success(
                        "Ticket Saved",
                        format!("\"{tname}\" has been updated successfully."),
                    );
                    act_reload.update(|n| *n += 1);
                    on_saved.run(());
                }
                Err(e) => toast.error("Save Failed", e.to_string()),
            }
            saving.set(false);
        });
    };

    let post_comment = move || {
        let Some(tid) = ticket_id.get_untracked() else {
            return;
        };
        let text = comment_text.get_untracked();
        let files: Vec<web_sys::File> = comment_files
            .get_untracked()
            .into_iter()
            .map(|(f, _, _)| f)
            .collect();
        if text.trim().is_empty() {
            toast.warning("Comment Required", "Add some text to go with your image.");
            return;
        }
        posting_comment.set(true);
        leptos::task::spawn_local(async move {
            let image_urls = if !files.is_empty() {
                match upload_image_files(&files, "comments").await {
                    Ok(r) => r.urls,
                    Err(msg) => {
                        toast.error("Upload Failed", msg);
                        posting_comment.set(false);
                        return;
                    }
                }
            } else {
                vec![]
            };

            match create_ticket_comment_fn(tid, text, image_urls).await {
                Ok(_) => {
                    comment_text.set(String::new());
                    clear_comment_files();
                    act_reload.update(|n| *n += 1);
                }
                Err(e) => toast.error("Comment Failed", e.to_string()),
            }
            posting_comment.set(false);
        });
    };

    let subtasks_memo = Memo::new(move |_| {
        let Some(tid) = ticket_id.get() else {
            return Vec::<TicketDto>::new();
        };
        all_tickets
            .get()
            .into_iter()
            .filter(|t| t.parent_id == Some(tid))
            .collect()
    });

    let parent_name_memo = Memo::new(move |_| {
        let pid = current_ticket.get()?.parent_id?;
        all_tickets
            .get()
            .into_iter()
            .find(|t| t.ticket_id == pid)
            .map(|p| p.name)
    });

    let is_subtask = move || current_ticket.get().is_some_and(|t| t.parent_id.is_some());

    view! {
        <div
            class="fixed inset-0 z-50 flex justify-end bg-foreground/30"
            on:click=move |_| on_close.run(())
        >
            <div
                class="relative flex h-full w-160 max-w-full flex-col bg-neutral-surface shadow-2xl border-l border-brand-100"
                on:click=move |ev| ev.stop_propagation()
            >
                // Drawer header
                <div class="flex items-center justify-between border-b border-border px-6 py-4">
                    <div>
                        <span class="font-mono text-xs font-semibold text-brand-600">
                            {move || {
                                if is_subtask() {
                                    "Subtask".to_string()
                                } else {
                                    ticket_id.get().map(ticket_code).unwrap_or_default()
                                }
                            }}
                        </span>
                        {move || parent_name_memo.get().map(|pn| view! {
                            <p class="text-xs text-muted-foreground">{format!("Parent: {pn}")}</p>
                        })}
                    </div>
                    <Button
                        variant=ButtonVariant::Ghost
                        size=ButtonSize::IconSm
                        class="text-muted-foreground"
                        attr:r#type="button"
                        attr:aria-label="Close drawer"
                        on:click=move |_| on_close.run(())
                    >
                        <Icon icon=i::LuX width="18" height="18" />
                    </Button>
                </div>

                // Scrollable body
                <div class="flex-1 overflow-y-auto px-6 py-5 space-y-6">
                    // Title + Status
                    <div class="space-y-3">
                        <Input
                            value=name
                            disabled=read_only
                            placeholder="Ticket title..."
                            class="text-base font-semibold disabled:bg-muted/40"
                            attr:maxlength="50"
                        />
                        <div class="flex flex-wrap items-center gap-3">
                            <SelectNative
                                value=status_str
                                disabled=read_only
                                class="h-8 w-auto py-1 text-xs font-medium"
                            >
                                <option value="PENDING">"Pending"</option>
                                <option value="IN_PROGRESS">"In Progress"</option>
                                <option value="FINISHED">"Finished"</option>
                            </SelectNative>
                        </div>
                    </div>

                    // Tags
                    <div>
                        <p class="text-[11px] font-semibold uppercase tracking-wider text-muted-foreground mb-2">"TAGS"</p>
                        <div class="flex flex-wrap gap-1.5">
                            {move || tags.get().into_iter().map(|tag| {
                                let t_id = tag.tag_id;
                                let selected = move || tag_ids.get().contains(&t_id);
                                view! {
                                    <button
                                        type="button"
                                        disabled=move || read_only.get()
                                        class=move || format!(
                                            "rounded-full border px-2.5 py-0.5 text-xs font-medium transition-all disabled:cursor-default {}",
                                            if selected() { "border-brand-600 bg-brand-50 text-brand-600" } else { "border-input text-muted-foreground" }
                                        )
                                        on:click=move |_| {
                                            if !read_only.get_untracked() {
                                                tag_ids.update(|s| { if !s.remove(&t_id) { s.insert(t_id); } });
                                            }
                                        }
                                    >
                                        {tag.name}
                                    </button>
                                }
                            }).collect_view()}
                        </div>
                    </div>

                    // Assignees & Watcher
                    <div class="grid grid-cols-1 sm:grid-cols-2 gap-4">
                        <div>
                            <p class="text-[11px] font-semibold uppercase tracking-wider text-muted-foreground mb-1.5">"ASSIGNED TO"</p>
                            <div class="max-h-28 overflow-y-auto rounded-md border border-input p-2 space-y-1">
                                {move || members.get().into_iter().map(|m| {
                                    let pid = m.profile_id;
                                    view! {
                                        <label class="flex items-center gap-2 text-xs">
                                            <input
                                                type="checkbox"
                                                disabled=move || read_only.get()
                                                prop:checked=move || assignee_ids.get().contains(&pid)
                                                on:change=move |_| {
                                                    if !read_only.get_untracked() {
                                                        assignee_ids.update(|s| { if !s.remove(&pid) { s.insert(pid); } });
                                                    }
                                                }
                                            />
                                            <span>{m.full_name()}</span>
                                        </label>
                                    }
                                }).collect_view()}
                            </div>
                        </div>
                        <div>
                            <p class="text-[11px] font-semibold uppercase tracking-wider text-muted-foreground mb-1.5">"WATCHER"</p>
                            <SelectNative value=watcher_id disabled=read_only class="text-xs">
                                <option value="">"None"</option>
                                {move || members.get().into_iter().map(|m| view! {
                                    <option value=m.profile_id.to_string()>{m.full_name()}</option>
                                }).collect_view()}
                            </SelectNative>
                        </div>
                    </div>

                    // Conditional API Details
                    <Show when=has_api_tag>
                        <div class="rounded-md border border-brand-100 bg-brand-10 p-3.5 space-y-2">
                            <p class="text-[11px] font-semibold uppercase tracking-wider text-brand-600">"API DETAILS"</p>
                            <div class="grid grid-cols-3 gap-2">
                                <SelectNative value=api_method disabled=read_only class="py-1.5 text-xs font-mono">
                                    <option value="GET">"GET"</option>
                                    <option value="POST">"POST"</option>
                                    <option value="PUT">"PUT"</option>
                                    <option value="DELETE">"DELETE"</option>
                                </SelectNative>
                                <Input
                                    value=api_route
                                    disabled=read_only
                                    placeholder="/api/v1/resource"
                                    class="col-span-2 py-1.5 text-xs font-mono"
                                />
                            </div>
                        </div>
                    </Show>

                    // Schedule & Timeline Dates + Linked Issue
                    <div class="space-y-3">
                        <p class="text-[11px] font-semibold uppercase tracking-wider text-muted-foreground">"SCHEDULE & TIMELINE DATES"</p>
                        <div class="grid grid-cols-2 gap-3">
                            <div>
                                <div class="flex items-center justify-between mb-1">
                                    <Label class="mb-0 text-[11px] text-muted-foreground">"PLANNED START"</Label>
                                    <Show when=move || !read_only.get()>
                                        <Button
                                            variant=ButtonVariant::Link
                                            size=ButtonSize::Sm
                                            class="h-auto p-0 text-[10px]"
                                            attr:r#type="button"
                                            on:click=move |_| plan_start.set(String::new())
                                        >"Clear"</Button>
                                    </Show>
                                </div>
                                <Input
                                    value=plan_start
                                    r#type="datetime-local"
                                    disabled=read_only
                                    class="px-2.5 py-1.5 text-xs"
                                />
                            </div>
                            <div>
                                <Label required=true class="text-[11px] text-muted-foreground">"DEADLINE"</Label>
                                <Input
                                    value=plan_end
                                    r#type="datetime-local"
                                    disabled=read_only
                                    class="px-2.5 py-1.5 text-xs"
                                />
                            </div>
                            <div>
                                <Label class="text-[11px] text-muted-foreground">"ACTUAL START"</Label>
                                <Input
                                    value=actual_start_display
                                    disabled=always_disabled
                                    class="bg-muted/40 px-2.5 py-1.5 text-xs text-muted-foreground"
                                />
                            </div>
                            <div>
                                <Label class="text-[11px] text-muted-foreground">"FINISH"</Label>
                                <Input
                                    value=actual_end_display
                                    disabled=always_disabled
                                    class="bg-muted/40 px-2.5 py-1.5 text-xs text-muted-foreground"
                                />
                            </div>
                        </div>

                        <div>
                            <Label class="text-[11px] text-muted-foreground">"LINKED ISSUE"</Label>
                            <SelectNative value=issue_id disabled=read_only class="text-xs">
                                <option value="">"Link an issue..."</option>
                                {move || {
                                    let current_issue_id = current_ticket.get().and_then(|t| t.issue_id);
                                    issues.get().into_iter().filter(move |x| {
                                        x.status == IssueStatus::Unlinked || Some(x.issue_id) == current_issue_id
                                    }).map(|x| view! {
                                        <option value=x.issue_id.to_string()>{x.name}</option>
                                    }).collect_view()
                                }}
                            </SelectNative>
                        </div>
                    </div>

                    // Description
                    <div>
                        <p class="text-[11px] font-semibold uppercase tracking-wider text-muted-foreground mb-1.5">"DESCRIPTION"</p>
                        <Textarea
                            value=desc
                            rows=4
                            disabled=read_only
                            placeholder="Add a description..."
                            class="disabled:bg-muted/40"
                            attr:maxlength="360"
                        />
                    </div>

                    // Subtasks (hidden when viewing a subtask)
                    <Show when=move || !is_subtask()>
                        <div class="space-y-2.5">
                            <div class="flex items-center justify-between">
                                <p class="text-xs font-semibold text-foreground">"Subtasks"</p>
                                <span class="text-xs text-muted-foreground">
                                    {move || {
                                        let subs = subtasks_memo.get();
                                        let done = subs.iter().filter(|s| s.status == TicketStatus::Finished).count();
                                        format!("{done} of {} complete", subs.len())
                                    }}
                                </span>
                            </div>
                            <Progress
                                class="h-1.5"
                                value=Signal::derive(move || {
                                    let subs = subtasks_memo.get();
                                    let done = subs.iter().filter(|s| s.status == TicketStatus::Finished).count();
                                    (done * 100).checked_div(subs.len()).unwrap_or(0) as f64
                                })
                            />
                            {move || {
                                let subs = subtasks_memo.get();
                                if subs.is_empty() {
                                    view! { <p class="text-xs text-muted-foreground">"No subtasks yet."</p> }.into_any()
                                } else {
                                    subs.into_iter().map(|s| {
                                        let sid = s.ticket_id;
                                        let (s_lbl, s_var) = match s.status {
                                            TicketStatus::Finished => ("Done", BadgeVariant::Success),
                                            TicketStatus::InProgress => ("In Progress", BadgeVariant::Warning),
                                            TicketStatus::Pending => ("Pending", BadgeVariant::Muted),
                                        };
                                        view! {
                                            <div class="flex items-center justify-between rounded-md border border-border px-3 py-2 text-xs">
                                                <button
                                                    type="button"
                                                    class="font-medium text-foreground hover:text-brand-600 cursor-pointer text-left truncate"
                                                    on:click=move |_| on_open_ticket.run(sid)
                                                >
                                                    {s.name}
                                                </button>
                                                <div class="flex items-center gap-2">
                                                    <Badge variant=s_var size=BadgeSize::Sm>{s_lbl}</Badge>
                                                    <Show when=move || !read_only.get()>
                                                        <Button
                                                            variant=ButtonVariant::Ghost
                                                            size=ButtonSize::IconXs
                                                            class="text-muted-foreground hover:text-destructive"
                                                            attr:r#type="button"
                                                            attr:aria-label="Remove subtask"
                                                            on:click=move |_| {
                                                                leptos::task::spawn_local(async move {
                                                                    match update_ticket_parent_fn(sid, None).await {
                                                                        Ok(()) => on_saved.run(()),
                                                                        Err(e) => toast.error("Remove Subtask Failed", e.to_string()),
                                                                    }
                                                                });
                                                            }
                                                        >
                                                            <Icon icon=i::LuX width="13" height="13" />
                                                        </Button>
                                                    </Show>
                                                </div>
                                            </div>
                                        }
                                    }).collect_view().into_any()
                                }
                            }}
                            <Show when=move || !read_only.get()>
                                <Button
                                    variant=ButtonVariant::Link
                                    size=ButtonSize::Sm
                                    class="h-auto p-0 text-xs"
                                    attr:r#type="button"
                                    on:click=move |_| {
                                        subtask_search.set(String::new());
                                        subtask_picker_open.set(true);
                                    }
                                >
                                    <Icon icon=i::LuPlus width="13" height="13" />
                                    <span>"Add subtask"</span>
                                </Button>
                            </Show>
                        </div>
                    </Show>

                    // Attachments & Activity (ALL | COMMENTS | HISTORY)
                    <Suspense fallback=|| view! { <p class="text-xs text-muted-foreground">"Loading activity…"</p> }>
                        {move || match activity_res.get() {
                            None => view! { <p class="text-xs text-muted-foreground">"Loading activity…"</p> }.into_any(),
                            Some(Err(_)) => view! {
                                <p class="text-xs text-destructive">
                                    "Couldn't load comments or attachments. "
                                    <Button
                                        variant=ButtonVariant::Link
                                        size=ButtonSize::Sm
                                        class="h-auto p-0 text-xs text-destructive underline"
                                        attr:r#type="button"
                                        on:click=move |_| act_reload.update(|n| *n += 1)
                                    >"Retry"</Button>
                                </p>
                            }.into_any(),
                            Some(Ok(act)) => view! {
                                <div class="space-y-5">
                                    {(!act.images.is_empty()).then(|| view! {
                                        <div>
                                            <p class="text-[11px] font-semibold uppercase tracking-wider text-muted-foreground mb-2">"ATTACHMENTS"</p>
                                            <div class="flex flex-wrap gap-2">
                                                {act.images.into_iter().map(|img| {
                                                    let s = img.image_src.clone();
                                                    let sc = s.clone();
                                                    view! {
                                                        <img src=s alt="Ticket attachment" class="h-16 w-16 rounded object-cover border border-border cursor-pointer" on:click=move |_| lightbox_src.set(Some(sc.clone())) />
                                                    }
                                                }).collect_view()}
                                            </div>
                                        </div>
                                    })}

                                    <Divider />
                                    <div class="space-y-3">
                                        <div class="flex items-center justify-between">
                                            <p class="text-[11px] font-semibold uppercase tracking-wider text-muted-foreground">"ACTIVITY"</p>
                                            <div class="flex gap-1">
                                                {[("all", "ALL"), ("comments", "COMMENTS"), ("history", "HISTORY")].into_iter().map(|(val, lbl)| {
                                                    view! {
                                                        <button
                                                            type="button"
                                                            class=move || format!(
                                                                "rounded px-2 py-0.5 text-[10px] font-semibold cursor-pointer {}",
                                                                if act_tab.get() == val { "bg-brand-600 text-white" } else { "bg-muted text-muted-foreground" }
                                                            )
                                                            on:click=move |_| act_tab.set(val)
                                                        >{lbl}</button>
                                                    }
                                                }).collect_view()}
                                            </div>
                                        </div>

                                        // Comment composer (Ctrl+Enter to post)
                                        <div class="space-y-2">
                                            <Textarea
                                                value=comment_text
                                                rows=2
                                                class="min-h-12 text-xs"
                                                placeholder="Add a comment... (Ctrl+Enter to post)"
                                                on:keydown=move |ev| {
                                                    if (ev.ctrl_key() || ev.meta_key()) && ev.key() == "Enter" {
                                                        ev.prevent_default();
                                                        post_comment();
                                                    }
                                                }
                                            />
                                            {move || {
                                                let list = comment_files.get();
                                                (!list.is_empty()).then(|| view! {
                                                    <div class="flex flex-wrap gap-1.5">
                                                        {list.into_iter().enumerate().map(|(idx, (_, fname, preview))| view! {
                                                            <div class="inline-flex items-center gap-1.5 rounded-md border border-border bg-muted/40 px-2 py-1 text-[11px]">
                                                                {preview.map(|u| view! {
                                                                    <img src=u alt=fname.clone() class="h-5 w-5 rounded object-cover" />
                                                                })}
                                                                <span class="max-w-32 truncate text-foreground">{fname}</span>
                                                                <button
                                                                    type="button"
                                                                    aria-label="Remove attached image"
                                                                    class="text-muted-foreground hover:text-destructive cursor-pointer"
                                                                    on:click=move |_| {
                                                                        comment_files.update(|items| {
                                                                            if idx < items.len() {
                                                                                let (_, _, u) = items.remove(idx);
                                                                                if let Some(url) = u {
                                                                                    revoke_object_url(&url);
                                                                                }
                                                                            }
                                                                        });
                                                                    }
                                                                >
                                                                    <Icon icon=i::LuX width="11" height="11" />
                                                                </button>
                                                            </div>
                                                        }).collect_view()}
                                                    </div>
                                                })
                                            }}
                                            <div class="flex items-center justify-between">
                                                <label class="inline-flex items-center gap-1 rounded border border-input px-2 py-1 text-[11px] text-muted-foreground hover:bg-muted cursor-pointer">
                                                    <Icon icon=i::LuImage width="12" height="12" />
                                                    <span>
                                                        {move || {
                                                            let n = comment_files.get().len();
                                                            if n == 0 { "Attach".to_string() } else { format!("{n} image(s)") }
                                                        }}
                                                    </span>
                                                    <input
                                                        type="file" accept="image/jpeg,image/png" multiple class="hidden"
                                                        on:change=move |ev| {
                                                            #[cfg(target_arch = "wasm32")]
                                                            {
                                                                use wasm_bindgen::JsCast;
                                                                if let Some(inp) = ev.target().and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok()) {
                                                                    if let Some(fl) = inp.files() {
                                                                        for idx in 0..fl.length() {
                                                                            if let Some(f) = fl.get(idx) {
                                                                                if f.size() > crate::ui::MAX_IMAGE_BYTES {
                                                                                    toast.error("File Too Large", format!("\"{}\" must be under 5MB.", f.name()));
                                                                                    continue;
                                                                                }
                                                                                let fname = f.name();
                                                                                let u = create_file_object_url(&f);
                                                                                comment_files.update(|l| l.push((f, fname, u)));
                                                                            }
                                                                        }
                                                                    }
                                                                    inp.set_value("");
                                                                }
                                                            }
                                                            #[cfg(not(target_arch = "wasm32"))]
                                                            { let _ = ev; }
                                                        }
                                                    />
                                                </label>
                                                <Button
                                                    size=ButtonSize::Sm
                                                    class="h-7 px-3"
                                                    attr:r#type="button"
                                                    attr:disabled=move || posting_comment.get()
                                                    on:click=move |_| post_comment()
                                                >
                                                    {move || if posting_comment.get() { "Posting..." } else { "Comment" }}
                                                </Button>
                                            </div>
                                        </div>

                                        // Feed (ALL tab merges comments and history chronologically)
                                        <div class="space-y-2.5">
                                            {match act_tab.get() {
                                                "comments" => act
                                                    .comments
                                                    .iter()
                                                    .map(|c| render_comment_card(c, lightbox_src))
                                                    .collect_view()
                                                    .into_any(),
                                                "history" => act
                                                    .history
                                                    .iter()
                                                    .map(render_history_row)
                                                    .collect_view()
                                                    .into_any(),
                                                _ => {
                                                    let mut entries: Vec<TimelineEntry<'_>> =
                                                        Vec::with_capacity(act.comments.len() + act.history.len());
                                                    entries.extend(act.comments.iter().map(TimelineEntry::Comment));
                                                    entries.extend(act.history.iter().map(TimelineEntry::History));
                                                    entries.sort_by_key(TimelineEntry::timestamp);
                                                    entries
                                                        .into_iter()
                                                        .map(|entry| match entry {
                                                            TimelineEntry::Comment(c) => {
                                                                render_comment_card(c, lightbox_src).into_any()
                                                            }
                                                            TimelineEntry::History(h) => {
                                                                render_history_row(h).into_any()
                                                            }
                                                        })
                                                        .collect_view()
                                                        .into_any()
                                                }
                                            }}
                                        </div>
                                    </div>
                                </div>
                            }.into_any(),
                        }}
                    </Suspense>
                </div>

                // Footer
                <DialogFooter class="mt-0 border-t border-border px-6 py-4">
                    <Button variant=ButtonVariant::Outline attr:r#type="button" on:click=move |_| on_close.run(())>"Cancel"</Button>
                    <Show when=move || !read_only.get()>
                        <Button
                            attr:r#type="button"
                            attr:disabled=move || saving.get()
                            on:click=on_save
                        >
                            {move || if saving.get() { "Saving..." } else { "Save Changes" }}
                        </Button>
                    </Show>
                </DialogFooter>
            </div>

            // Subtask Selection Modal
            <Modal
                open=Signal::derive(move || subtask_picker_open.get())
                on_close=Callback::new(move |()| subtask_picker_open.set(false))
                max_width="max-w-md"
            >
                <div class="space-y-4">
                    <DialogTitle class="text-base">"Add Subtask"</DialogTitle>
                    <Input
                        value=subtask_search
                        r#type="search"
                        placeholder="Search tickets..."
                    />
                    <div class="max-h-60 overflow-y-auto divide-y divide-border border border-border rounded-md">
                        {move || {
                            let Some(tid) = ticket_id.get() else {
                                return view! { <div /> }.into_any();
                            };
                            let q = subtask_search.get().to_lowercase();
                            let all = all_tickets.get();
                            let parent_ids_with_children: HashSet<Uuid> = all
                                .iter()
                                .filter_map(|t| t.parent_id)
                                .collect();
                            let avail: Vec<TicketDto> = all
                                .into_iter()
                                .filter(|t| {
                                    t.ticket_id != tid
                                        && t.parent_id.is_none()
                                        && !parent_ids_with_children.contains(&t.ticket_id)
                                        && t.status != TicketStatus::Finished
                                        && (q.is_empty() || t.name.to_lowercase().contains(&q))
                                })
                                .collect();
                            if avail.is_empty() {
                                return view! {
                                    <p class="p-4 text-center text-xs text-muted-foreground">
                                        {if q.is_empty() {
                                            "All other tickets are either subtasks already or finished."
                                        } else {
                                            "No available tickets match your search."
                                        }}
                                    </p>
                                }.into_any();
                            }
                            avail.into_iter().map(|cand| {
                                let cid = cand.ticket_id;
                                view! {
                                    <div class="flex items-center justify-between px-3 py-2 text-xs">
                                        <span class="truncate font-medium">{cand.name}</span>
                                        <Button
                                            size=ButtonSize::Sm
                                            class="h-6 px-2.5"
                                            attr:r#type="button"
                                            on:click=move |_| {
                                                leptos::task::spawn_local(async move {
                                                    match update_ticket_parent_fn(cid, Some(tid)).await {
                                                        Ok(()) => {
                                                            subtask_picker_open.set(false);
                                                            on_saved.run(());
                                                        }
                                                        Err(e) => toast.error("Add Subtask Failed", e.to_string()),
                                                    }
                                                });
                                            }
                                        >"Add"</Button>
                                    </div>
                                }
                            }).collect_view().into_any()
                        }}
                    </div>
                </div>
            </Modal>
        </div>
    }
}

enum TimelineEntry<'a> {
    Comment(&'a CommentDto),
    History(&'a HistoryEventDto),
}

impl TimelineEntry<'_> {
    fn timestamp(&self) -> chrono::DateTime<Utc> {
        match self {
            Self::Comment(c) => c.creation_date,
            Self::History(h) => h.performed_at,
        }
    }
}

fn render_comment_card(c: &CommentDto, lightbox_src: RwSignal<Option<String>>) -> impl IntoView {
    let author = c.author_name.clone();
    let created = format_datetime_readable(c.creation_date);
    let desc = c.description.clone();
    let images = c.images.clone();
    view! {
        <div class="rounded-md bg-muted/40 p-3 space-y-1">
            <div class="flex justify-between text-[11px]">
                <span class="font-semibold text-foreground">{author}</span>
                <span class="text-muted-foreground">{created}</span>
            </div>
            <p class="text-xs text-foreground whitespace-pre-wrap">{desc}</p>
            {(!images.is_empty()).then(|| view! {
                <div class="flex flex-wrap gap-1.5 pt-1">
                    {images.into_iter().map(|img| {
                        let s = img.image_src;
                        let sc = s.clone();
                        view! {
                            <img src=s alt="Comment image" class="h-12 w-12 rounded object-cover cursor-pointer" on:click=move |_| lightbox_src.set(Some(sc.clone())) />
                        }
                    }).collect_view()}
                </div>
            })}
        </div>
    }
}

fn render_history_row(h: &HistoryEventDto) -> impl IntoView {
    let performer = h.performer_name.clone();
    let sentence = format_history_sentence(h);
    let performed = format_datetime_readable(h.performed_at);
    view! {
        <div class="flex items-start gap-2.5 text-xs text-muted-foreground">
            <span class="mt-0.5 rounded-full bg-brand-50 p-1 text-brand-600">
                <Icon icon=i::LuHistory width="11" height="11" />
            </span>
            <div>
                <p>
                    <span class="font-medium text-foreground">{performer}</span>
                    " "
                    {sentence}
                </p>
                <p class="text-[10px]">{performed}</p>
            </div>
        </div>
    }
}

fn format_history_sentence(h: &HistoryEventDto) -> String {
    let parsed: Option<serde_json::Value> = h
        .details
        .as_deref()
        .and_then(|s| serde_json::from_str(s).ok());
    let get_str = |key: &str| {
        parsed
            .as_ref()
            .and_then(|v| v.get(key))
            .and_then(|x| x.as_str())
            .map(String::from)
    };
    match h.action {
        HistoryAction::Created => match get_str("ticket_name") {
            Some(n) => format!("created the ticket “{n}”"),
            None => "created the ticket".to_string(),
        },
        HistoryAction::Finished => match get_str("from") {
            Some(f) => format!("marked the ticket as finished (from {f})"),
            None => "marked the ticket as finished".to_string(),
        },
        HistoryAction::UpdatedStatus => format!(
            "changed status from {} to {}",
            get_str("from").unwrap_or_default(),
            get_str("to").unwrap_or_default()
        ),
        HistoryAction::Renamed => format!(
            "renamed the ticket from “{}” to “{}”",
            get_str("from").unwrap_or_default(),
            get_str("to").unwrap_or_default()
        ),
        HistoryAction::CommentAdded => "added a comment".to_string(),
        HistoryAction::Assigned => format!(
            "assigned {}",
            h.target_name.as_deref().unwrap_or("a member")
        ),
        HistoryAction::Unassigned => format!(
            "unassigned {}",
            h.target_name.as_deref().unwrap_or("a member")
        ),
        HistoryAction::WatcherChanged => format!(
            "updated watcher ({})",
            h.target_name.as_deref().unwrap_or("updated")
        ),
        HistoryAction::Delete => match get_str("ticket_name") {
            Some(n) => format!("deleted the ticket “{n}”"),
            None => "deleted the ticket".to_string(),
        },
    }
}

#[derive(Clone, PartialEq, Eq)]
enum TagView {
    List,
    Create,
    Edit(TagDto),
    Delete(TagDto),
}

#[component]
fn TagManagerModal(
    open: Signal<bool>,
    tags: Signal<Vec<TagDto>>,
    on_close: Callback<()>,
    on_changed: Callback<()>,
) -> impl IntoView {
    let toast = use_toast();
    let view_mode = RwSignal::new(TagView::List);
    let search = RwSignal::new(String::new());

    let f_name = RwSignal::new(String::new());
    let f_desc = RwSignal::new(String::new());
    let f_color = RwSignal::new("#3B82F6".to_string());
    let busy = RwSignal::new(false);

    Effect::new(move |_| {
        if open.get() {
            view_mode.set(TagView::List);
            search.set(String::new());
        }
    });

    view! {
        <Modal open=open on_close=on_close max_width="max-w-xl">
            {move || match view_mode.get() {
                TagView::List => view! {
                    <div class="space-y-4">
                        <div>
                            <DialogTitle>"Tags"</DialogTitle>
                            <DialogDescription class="text-sm">"Manage the tags used across your projects."</DialogDescription>
                        </div>
                        <Input
                            value=search
                            r#type="search"
                            placeholder="Search tags by name or description..."
                        />
                        <div class="max-h-72 overflow-y-auto rounded-md border border-border">
                            {move || {
                                let q = search.get().trim().to_lowercase();
                                let list: Vec<TagDto> = tags
                                    .get()
                                    .into_iter()
                                    .filter(|t| {
                                        q.is_empty()
                                            || t.name.to_lowercase().contains(&q)
                                            || t.description.as_deref().unwrap_or("").to_lowercase().contains(&q)
                                    })
                                    .collect();
                                if list.is_empty() {
                                    return view! { <LackingStatus /> }.into_any();
                                }
                                view! {
                                    <Table>
                                        <TableHeader>
                                            <TableRow class="border-t-0 hover:bg-transparent">
                                                <TableHead class="px-3 py-2">"NAME"</TableHead>
                                                <TableHead class="px-3 py-2">"DESCRIPTION"</TableHead>
                                                <TableHead class="px-3 py-2 text-right"><span class="sr-only">"Actions"</span></TableHead>
                                            </TableRow>
                                        </TableHeader>
                                        <TableBody>
                                            {list.into_iter().map(|tag| {
                                                let t_edit = tag.clone();
                                                let t_del = tag.clone();
                                                view! {
                                                    <TableRow>
                                                        <TableCell class="px-3 py-2.5">
                                                            <TagBadge name=tag.name.clone() color=tag.color.clone() />
                                                        </TableCell>
                                                        <TableCell class="px-3 py-2.5 text-xs text-muted-foreground">
                                                            {tag.description.clone().unwrap_or_else(|| "No description".into())}
                                                        </TableCell>
                                                        <TableCell class="px-3 py-2.5 text-right">
                                                            <div class="inline-flex gap-1">
                                                                <Button
                                                                    variant=ButtonVariant::Ghost
                                                                    size=ButtonSize::IconXs
                                                                    class="text-muted-foreground"
                                                                    attr:r#type="button"
                                                                    attr:title=format!("Edit {}", t_edit.name)
                                                                    on:click=move |_| {
                                                                        f_name.set(t_edit.name.clone());
                                                                        f_desc.set(t_edit.description.clone().unwrap_or_default());
                                                                        f_color.set(t_edit.color.clone().unwrap_or_else(|| "#3B82F6".into()));
                                                                        view_mode.set(TagView::Edit(t_edit.clone()));
                                                                    }
                                                                >
                                                                    <Icon icon=i::LuPencil width="14" height="14" />
                                                                </Button>
                                                                {(!tag.is_protected).then(|| view! {
                                                                    <Button
                                                                        variant=ButtonVariant::Ghost
                                                                        size=ButtonSize::IconXs
                                                                        class="text-muted-foreground hover:bg-red-50 hover:text-destructive"
                                                                        attr:r#type="button"
                                                                        attr:title=format!("Delete {}", t_del.name)
                                                                        on:click=move |_| view_mode.set(TagView::Delete(t_del.clone()))
                                                                    >
                                                                        <Icon icon=i::LuTrash2 width="14" height="14" />
                                                                    </Button>
                                                                })}
                                                            </div>
                                                        </TableCell>
                                                    </TableRow>
                                                }
                                            }).collect_view()}
                                        </TableBody>
                                    </Table>
                                }.into_any()
                            }}
                        </div>
                        <DialogFooter class="mt-2">
                            <Button variant=ButtonVariant::Outline attr:r#type="button" on:click=move |_| on_close.run(())>"Cancel"</Button>
                            <Button
                                attr:r#type="button"
                                on:click=move |_| {
                                    f_name.set(String::new());
                                    f_desc.set(String::new());
                                    f_color.set("#3B82F6".to_string());
                                    view_mode.set(TagView::Create);
                                }
                            >"Create Tag"</Button>
                        </DialogFooter>
                    </div>
                }.into_any(),
                TagView::Create | TagView::Edit(_) => {
                    let edit_id = match view_mode.get() {
                        TagView::Edit(t) => Some(t.tag_id),
                        _ => None,
                    };
                    view! {
                        <div class="space-y-4">
                            <DialogTitle>
                                {if edit_id.is_some() { "Edit Tag" } else { "Create Tag" }}
                            </DialogTitle>
                            <FormField label="Tag Name" required=true>
                                <Input
                                    value=f_name
                                    placeholder="e.g. Production"
                                    attr:maxlength="12"
                                />
                            </FormField>
                            <FormField label="Description">
                                <Textarea
                                    value=f_desc
                                    rows=3
                                    placeholder="Used for critical infrastructure."
                                    attr:maxlength="40"
                                />
                            </FormField>
                            <div>
                                <Label class="mb-0">"Tag Color"</Label>
                                <ColorPicker selected=f_color />
                            </div>
                            <DialogFooter class="mt-2">
                                <Button variant=ButtonVariant::Outline attr:r#type="button" on:click=move |_| view_mode.set(TagView::List)>"Cancel"</Button>
                                <Button
                                    attr:r#type="button"
                                    attr:disabled=move || busy.get()
                                    on:click=move |_| {
                                        let nm = f_name.get_untracked();
                                        let ds = Some(f_desc.get_untracked());
                                        let cl = Some(f_color.get_untracked());
                                        busy.set(true);
                                        leptos::task::spawn_local(async move {
                                            let res = match edit_id {
                                                Some(id) => update_tag_fn(TagUpdateInput { tag_id: id, name: nm, description: ds, color: cl }).await.map(|_| ()),
                                                None => create_tag_fn(TagCreateInput { name: nm, description: ds, color: cl }).await.map(|_| ()),
                                            };
                                            match res {
                                                Ok(()) => {
                                                    on_changed.run(());
                                                    view_mode.set(TagView::List);
                                                }
                                                Err(e) => toast.error("Tag Error", e.to_string()),
                                            }
                                            busy.set(false);
                                        });
                                    }
                                >"Save Tag"</Button>
                            </DialogFooter>
                        </div>
                    }.into_any()
                }
                TagView::Delete(tag) => {
                    let tid = tag.tag_id;
                    view! {
                        <div class="space-y-4">
                            <DialogTitle>"Delete Tag"</DialogTitle>
                            <p class="text-sm text-muted-foreground">
                                "Are you sure you want to delete the tag, "
                                <TagBadge name=tag.name color=tag.color />
                                "? This action cannot be undone."
                            </p>
                            <DialogFooter class="mt-2">
                                <Button variant=ButtonVariant::Outline attr:r#type="button" on:click=move |_| view_mode.set(TagView::List)>"Cancel"</Button>
                                <Button
                                    variant=ButtonVariant::Destructive
                                    attr:r#type="button"
                                    attr:disabled=move || busy.get()
                                    on:click=move |_| {
                                        busy.set(true);
                                        leptos::task::spawn_local(async move {
                                            match delete_tag_fn(tid).await {
                                                Ok(()) => {
                                                    on_changed.run(());
                                                    view_mode.set(TagView::List);
                                                }
                                                Err(e) => toast.error("Delete Failed", e.to_string()),
                                            }
                                            busy.set(false);
                                        });
                                    }
                                >"Delete Tag"</Button>
                            </DialogFooter>
                        </div>
                    }.into_any()
                }
            }}
        </Modal>
    }
}
