use crate::api::{
    create_gate_comment_fn, decide_gate_fn, get_gate_comments_fn, get_gate_overview_fn,
};
use crate::shell::{AppShell, BreadcrumbItem, use_breadcrumbs};
#[cfg(target_arch = "wasm32")]
use crate::ui::create_file_object_url;
use crate::ui::{
    Alert, AlertVariant, BackLink, Badge, BadgeSize, BadgeVariant, Button, ButtonSize,
    ButtonVariant, Card, CardTitle, DialogDescription, DialogFooter, DialogTitle, Divider, Empty,
    EmptyDescription, EmptyTitle, ImageLightbox, Label, Modal, PageHeader, PageSubtitle, PageTitle,
    Skeleton, Textarea, format_date_short, format_datetime_readable, revoke_object_url,
    upload_image_files, use_toast,
};
use domain::{GateDecisionInput, GateItemDto, GateStatus, get_initials};
use icondata as i;
use leptos::prelude::*;
use leptos_icons::Icon;
use leptos_router::hooks::use_params_map;
use std::collections::HashSet;
use uuid::Uuid;

fn gate_skeleton() -> impl IntoView {
    view! {
        <div class="space-y-6 py-4">
            <Skeleton class="h-9 w-64" />
            <div class="grid grid-cols-1 gap-6 lg:grid-cols-12">
                <div class="lg:col-span-8 space-y-4">
                    <Skeleton class="h-36 w-full" />
                    <Skeleton class="h-36 w-full" />
                </div>
                <Skeleton class="lg:col-span-4 h-72 w-full" />
            </div>
        </div>
    }
}

#[component]
pub fn GateOverviewPage() -> impl IntoView {
    let toast = use_toast();
    let bc = use_breadcrumbs();
    let params = use_params_map();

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

    let reload = RwSignal::new(0u32);
    let overview_res = Resource::new(
        move || (stage_id.get(), reload.get()),
        |(sid, _)| async move {
            match sid {
                Some(id) => get_gate_overview_fn(id).await,
                None => Err(ServerFnError::new("Invalid stage ID")),
            }
        },
    );

    Effect::new(move |_| {
        if let Some(Ok(ov)) = overview_res.get() {
            bc.set(vec![
                BreadcrumbItem {
                    label: "Projects".to_string(),
                    href: Some("/projects".to_string()),
                },
                BreadcrumbItem {
                    label: ov.tree.project_name.clone(),
                    href: Some(format!("/projects/{}", ov.tree.project_id)),
                },
                BreadcrumbItem {
                    label: ov.tree.name.clone(),
                    href: Some(format!(
                        "/projects/{}/stages/{}",
                        ov.tree.project_id, ov.tree.stage_id
                    )),
                },
                BreadcrumbItem {
                    label: "Gate".to_string(),
                    href: None,
                },
            ]);
        }
    });

    let collapsed_phases = RwSignal::new(HashSet::<Uuid>::new());
    let lightbox_src = RwSignal::new(None::<String>);

    // Give Feedback Modal (Approve / Decline)
    let give_decision = RwSignal::new(None::<(Uuid, GateStatus)>);
    let fb_text = RwSignal::new(String::new());
    let skip_fb = RwSignal::new(false);
    let fb_files = RwSignal::new_local(Vec::<(web_sys::File, Option<String>)>::new());
    let fb_busy = RwSignal::new(false);

    // Feedback History Modal
    let history_open = RwSignal::new(false);

    // Discussion Modal
    let discussion_gate = RwSignal::new(None::<(GateItemDto, bool)>); // (gate, is_latest)
    let disc_reload = RwSignal::new(0u32);
    let disc_comments = Resource::new(
        move || {
            (
                discussion_gate.get().map(|(g, _)| g.gate_id),
                disc_reload.get(),
            )
        },
        |(gid, _)| async move {
            match gid {
                Some(id) => get_gate_comments_fn(id).await,
                None => Ok(vec![]),
            }
        },
    );
    let disc_text = RwSignal::new(String::new());
    let disc_files = RwSignal::new_local(Vec::<(web_sys::File, Option<String>)>::new());
    let disc_busy = RwSignal::new(false);

    let clear_fb_files = move || {
        fb_files.with_untracked(|list| {
            for (_, u) in list {
                if let Some(url) = u {
                    revoke_object_url(url);
                }
            }
        });
        fb_files.set(vec![]);
    };

    let clear_disc_files = move || {
        disc_files.with_untracked(|list| {
            for (_, u) in list {
                if let Some(url) = u {
                    revoke_object_url(url);
                }
            }
        });
        disc_files.set(vec![]);
    };

    on_cleanup(move || {
        clear_fb_files();
        clear_disc_files();
    });

    let append_image_files = move |ev: leptos::ev::Event, to_disc: bool| {
        #[cfg(target_arch = "wasm32")]
        {
            use wasm_bindgen::JsCast;
            if let Some(inp) = ev
                .target()
                .and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok())
            {
                if let Some(files) = inp.files() {
                    for idx in 0..files.length() {
                        if let Some(f) = files.get(idx) {
                            if f.size() > crate::ui::MAX_IMAGE_BYTES {
                                toast.error(
                                    "File Too Large",
                                    format!("\"{}\" must be under 5MB.", f.name()),
                                );
                                continue;
                            }
                            let p = create_file_object_url(&f);
                            if to_disc {
                                disc_files.update(|list| list.push((f, p)));
                            } else {
                                fb_files.update(|list| list.push((f, p)));
                            }
                        }
                    }
                }
                inp.set_value("");
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = (ev, to_disc);
        }
    };

    let on_submit_decision = move |_| {
        let Some((gate_id, decision)) = give_decision.get_untracked() else {
            return;
        };
        let skipped = skip_fb.get_untracked();
        let text = fb_text.get_untracked();
        let files: Vec<web_sys::File> = fb_files
            .get_untracked()
            .into_iter()
            .map(|(f, _)| f)
            .collect();

        if !skipped && text.trim().is_empty() && files.is_empty() {
            toast.warning(
                "Feedback Required",
                "Write feedback or check 'I don’t want to give feedback'.",
            );
            return;
        }
        fb_busy.set(true);
        let is_approved = decision == GateStatus::Approved;
        leptos::task::spawn_local(async move {
            let image_urls = if !skipped && !files.is_empty() {
                match upload_image_files(&files, "gates").await {
                    Ok(res) => res.urls,
                    Err(msg) => {
                        toast.error("Upload Failed", msg);
                        fb_busy.set(false);
                        return;
                    }
                }
            } else {
                vec![]
            };
            let feedback = if skipped {
                "No feedback provided.".to_string()
            } else {
                text
            };

            match decide_gate_fn(GateDecisionInput {
                gate_id,
                decision,
                feedback,
                image_urls,
            })
            .await
            {
                Ok(()) => {
                    let title = if is_approved {
                        "Gate Approved"
                    } else {
                        "Gate Rejected"
                    };
                    let desc = if skipped {
                        if is_approved {
                            "Stage Gate approved without feedback."
                        } else {
                            "Stage Gate rejected without feedback."
                        }
                    } else {
                        "Feedback and decision submitted successfully."
                    };
                    if is_approved {
                        toast.success(title, desc);
                    } else {
                        toast.error(title, desc);
                    }
                    clear_fb_files();
                    give_decision.set(None);
                    reload.update(|n| *n += 1);
                }
                Err(e) => toast.error(
                    if is_approved {
                        "Approval Failed"
                    } else {
                        "Rejection Failed"
                    },
                    e.to_string(),
                ),
            }
            fb_busy.set(false);
        });
    };

    let on_post_discussion = move |_| {
        let Some((gate, can_comment)) = discussion_gate.get_untracked() else {
            return;
        };
        if !can_comment {
            return;
        }
        let text = disc_text.get_untracked();
        let files: Vec<web_sys::File> = disc_files
            .get_untracked()
            .into_iter()
            .map(|(f, _)| f)
            .collect();
        if text.trim().is_empty() && files.is_empty() {
            return;
        }
        disc_busy.set(true);
        leptos::task::spawn_local(async move {
            let image_urls = if !files.is_empty() {
                match upload_image_files(&files, "gates").await {
                    Ok(res) => res.urls,
                    Err(msg) => {
                        toast.error("Upload Failed", msg);
                        disc_busy.set(false);
                        return;
                    }
                }
            } else {
                vec![]
            };

            match create_gate_comment_fn(gate.gate_id, text, image_urls).await {
                Ok(_) => {
                    toast.success(
                        "Comment Added",
                        "Your comment was added to the gate discussion.",
                    );
                    disc_text.set(String::new());
                    clear_disc_files();
                    disc_reload.update(|n| *n += 1);
                    reload.update(|n| *n += 1);
                }
                Err(e) => toast.error("Comment Failed", e.to_string()),
            }
            disc_busy.set(false);
        });
    };

    view! {
        <AppShell>
            {move || {
                let back = project_id.get().map(|id| format!("/projects/{id}")).unwrap_or_else(|| "/projects".into());
                view! { <BackLink href=back /> }
            }}

            <Suspense fallback=gate_skeleton>
                {move || match overview_res.get() {
                    None => gate_skeleton().into_any(),
                    Some(Err(_)) => view! { <Alert variant=AlertVariant::Destructive>"Failed to load the stage structure."</Alert> }.into_any(),
                    Some(Ok(ov)) => {
                        let latest_gate = ov.gates.first().cloned();
                        let can_decide_now = ov.can_decide
                            && latest_gate.as_ref().is_some_and(|g| g.status == GateStatus::Pending);
                        let phases_finished = ov.phases_finished;
                        let disabled_title = if !phases_finished { "All phases under this stage must be finished first." } else { "" };
                        let gates_for_modal = StoredValue::new(ov.gates.clone());
                        let latest_gate_id = latest_gate.as_ref().map(|g| g.gate_id);

                        let (st_label, st_variant, st_dot_cls) = match latest_gate.as_ref().map(|g| g.status).unwrap_or(GateStatus::Pending) {
                            GateStatus::Approved => ("Approved", BadgeVariant::Success, "bg-emerald-500"),
                            GateStatus::Rejected => ("Rejected", BadgeVariant::Destructive, "bg-red-500"),
                            GateStatus::Pending => ("Pending Review", BadgeVariant::Warning, "bg-amber-500"),
                        };

                        view! {
                            <div class="space-y-6">
                                <PageHeader>
                                    <div>
                                        <PageTitle>{ov.tree.name.clone()}</PageTitle>
                                        <PageSubtitle>"Review stage structure, hierarchy, and approval status."</PageSubtitle>
                                    </div>
                                </PageHeader>

                                <div class="grid grid-cols-1 gap-6 lg:grid-cols-12">
                                    // Left: Phase -> Module -> Workflow hierarchy tree
                                    <div class="lg:col-span-8 space-y-4">
                                        {if ov.tree.phases.is_empty() {
                                            view! { <Empty><EmptyTitle>"No phases yet."</EmptyTitle></Empty> }.into_any()
                                        } else {
                                            ov.tree.phases.into_iter().map(|ph| {
                                                let pid = ph.phase_id;
                                                let done = ph.actual_end_at.is_some();
                                                let is_collapsed = move || {
                                                    let toggled = collapsed_phases.get().contains(&pid);
                                                    if done { !toggled } else { toggled }
                                                };
                                                view! {
                                                    <Card class="overflow-hidden">
                                                        <button
                                                            type="button"
                                                            class="flex w-full items-center justify-between gap-3 px-5 py-4 text-left hover:bg-muted/30 cursor-pointer"
                                                            on:click=move |_| {
                                                                collapsed_phases.update(|set| { if !set.remove(&pid) { set.insert(pid); } });
                                                            }
                                                        >
                                                            <div class="flex items-center gap-3 min-w-0">
                                                                <span class="text-muted-foreground">
                                                                    {move || if is_collapsed() {
                                                                        view! { <Icon icon=i::LuChevronRight width="16" height="16" /> }.into_any()
                                                                    } else {
                                                                        view! { <Icon icon=i::LuChevronDown width="16" height="16" /> }.into_any()
                                                                    }}
                                                                </span>
                                                                <div class="min-w-0">
                                                                    <div class="flex items-center gap-2">
                                                                        <span class=format!("text-sm font-semibold {}", if done { "line-through text-muted-foreground" } else { "text-foreground" })>
                                                                            {format!("Phase {}: {}", ph.number, ph.name)}
                                                                        </span>
                                                                        {done.then(|| view! { <Badge variant=BadgeVariant::Success size=BadgeSize::Sm>"Completed"</Badge> })}
                                                                    </div>
                                                                    <p class="mt-0.5 text-[11px] font-mono text-muted-foreground">
                                                                        {format!(
                                                                            "PLANNED: {} – {} · ACTUAL: {} – {}",
                                                                            format_date_short(ph.plan_start_at),
                                                                            format_date_short(ph.plan_end_at),
                                                                            ph.actual_start_at.map(format_date_short).unwrap_or_else(|| "Not started".into()),
                                                                            ph.actual_end_at.map(format_date_short).unwrap_or_else(|| "Not finished".into()),
                                                                        )}
                                                                    </p>
                                                                </div>
                                                            </div>
                                                        </button>

                                                        <Show when=move || !is_collapsed()>
                                                            <div class="border-t border-border px-5 py-4 space-y-3 bg-neutral-surface-subtle">
                                                                {ph.modules.iter().map(|m| {
                                                                    let m_done = m.actual_end_at.is_some();
                                                                    view! {
                                                                        <div class="rounded-md border border-border bg-neutral-surface p-4 space-y-2.5">
                                                                            <div class="flex items-center justify-between">
                                                                                <p class="text-sm font-semibold text-foreground">{m.name.clone()}</p>
                                                                                {m_done.then(|| view! { <Badge variant=BadgeVariant::Success size=BadgeSize::Sm>"Completed"</Badge> })}
                                                                            </div>
                                                                            <div class="space-y-1.5 pl-2 border-l-2 border-brand-100">
                                                                                {m.workflows.iter().map(|w| {
                                                                                    let w_done = w.actual_end_at.is_some();
                                                                                    view! {
                                                                                        <div class="flex items-center justify-between text-xs py-1">
                                                                                            <div class="flex items-center gap-2 min-w-0">
                                                                                                <span class=if w_done { "text-emerald-600" } else { "text-muted-foreground" }>
                                                                                                    {if w_done {
                                                                                                        view! { <Icon icon=i::LuCircleCheck width="14" height="14" /> }.into_any()
                                                                                                    } else {
                                                                                                        view! { <Icon icon=i::LuFileText width="14" height="14" /> }.into_any()
                                                                                                    }}
                                                                                                </span>
                                                                                                <span class="font-medium text-foreground truncate">{w.name.clone()}</span>
                                                                                            </div>
                                                                                            <div class="flex items-center gap-3 shrink-0 text-muted-foreground">
                                                                                                <span class="font-mono">{format!("{}%", w.progress)}</span>
                                                                                                <span>{format!("{} – {}", format_date_short(w.plan_start_at), format_date_short(w.plan_end_at))}</span>
                                                                                            </div>
                                                                                        </div>
                                                                                    }
                                                                                }).collect_view()}
                                                                            </div>
                                                                        </div>
                                                                    }
                                                                }).collect_view()}
                                                            </div>
                                                        </Show>
                                                    </Card>
                                                }
                                            }).collect_view().into_any()
                                        }}
                                    </div>

                                    // Right: Approval Panel
                                    <div class="lg:col-span-4 space-y-4">
                                        <Card class="p-6 space-y-5">
                                            <CardTitle>"Approval Panel"</CardTitle>

                                            <div>
                                                <p class="text-[11px] font-semibold uppercase tracking-wider text-muted-foreground mb-1.5">"CURRENT STATUS"</p>
                                                <Badge variant=st_variant class="gap-2 px-3 py-1 font-medium">
                                                    <span class=format!("h-2 w-2 rounded-full {st_dot_cls}")></span>
                                                    {st_label}
                                                </Badge>
                                            </div>

                                            <Divider />

                                            <div>
                                                <p class="text-[11px] font-semibold uppercase tracking-wider text-muted-foreground mb-2">"LATEST GATE"</p>
                                                {match &latest_gate {
                                                    Some(g) => {
                                                        let num_txt = g.number.map(|n| n.to_string()).unwrap_or_else(|| "—".into());
                                                        if let Some(reviewer) = &g.reviewer_name {
                                                            view! {
                                                                <div class="flex items-center gap-3">
                                                                    <span class="flex h-9 w-9 items-center justify-center rounded-full bg-brand-600 text-xs font-bold text-white">
                                                                        {get_initials(reviewer)}
                                                                    </span>
                                                                    <div>
                                                                        <p class="text-sm font-medium text-foreground">{reviewer.clone()}</p>
                                                                        <p class="text-xs text-muted-foreground">
                                                                            {format!("Gate #{num_txt} · {}", g.status.as_str().to_lowercase())}
                                                                        </p>
                                                                    </div>
                                                                </div>
                                                            }.into_any()
                                                        } else {
                                                            view! {
                                                                <div>
                                                                    <p class="text-sm font-medium text-foreground">{format!("Gate #{num_txt}")}</p>
                                                                    <p class="text-xs text-muted-foreground">"Awaiting the client's decision"</p>
                                                                </div>
                                                            }.into_any()
                                                        }
                                                    }
                                                    None => view! { <p class="text-xs text-muted-foreground">"No gates yet."</p> }.into_any(),
                                                }}
                                            </div>

                                            <Divider />

                                            <div class="space-y-2.5">
                                                {if can_decide_now {
                                                    let gid = latest_gate.as_ref().unwrap().gate_id;
                                                    view! {
                                                        <div class="space-y-2">
                                                            <Button
                                                                variant=ButtonVariant::Success size=ButtonSize::Full class="h-10"
                                                                attr:r#type="button" attr:disabled=!phases_finished attr:title=disabled_title
                                                                on:click=move |_| {
                                                                    fb_text.set(String::new());
                                                                    skip_fb.set(false);
                                                                    clear_fb_files();
                                                                    give_decision.set(Some((gid, GateStatus::Approved)));
                                                                }
                                                            >"Approve Stage Gate"</Button>
                                                            <Button
                                                                variant=ButtonVariant::Destructive size=ButtonSize::Full class="h-10"
                                                                attr:r#type="button" attr:disabled=!phases_finished attr:title=disabled_title
                                                                on:click=move |_| {
                                                                    fb_text.set(String::new());
                                                                    skip_fb.set(false);
                                                                    clear_fb_files();
                                                                    give_decision.set(Some((gid, GateStatus::Rejected)));
                                                                }
                                                            >"Decline Stage Gate"</Button>
                                                        </div>
                                                    }.into_any()
                                                } else {
                                                    view! {
                                                        <Alert class="border-transparent bg-muted/50 p-3 text-xs text-muted-foreground">
                                                            "Only the project’s client can approve or decline stage gates."
                                                        </Alert>
                                                    }.into_any()
                                                }}

                                                <Button
                                                    variant=ButtonVariant::Secondary size=ButtonSize::Full class="text-xs font-semibold"
                                                    attr:r#type="button"
                                                    on:click=move |_| history_open.set(true)
                                                >"View Gate Feedback"</Button>
                                            </div>
                                        </Card>
                                    </div>
                                </div>

                                // Gate Feedback History Modal
                                <Modal
                                    open=Signal::derive(move || history_open.get())
                                    on_close=Callback::new(move |()| history_open.set(false))
                                    max_width="max-w-2xl"
                                >
                                    <div class="space-y-4">
                                        <div>
                                            <DialogTitle>"Gate Feedback"</DialogTitle>
                                            <DialogDescription class="text-sm">"Review client comments and feedback entries for this stage’s gates. Newest gates first."</DialogDescription>
                                        </div>
                                        <div class="space-y-3 max-h-[60vh] overflow-y-auto">
                                            {move || {
                                                let list = gates_for_modal.get_value();
                                                if list.is_empty() {
                                                    return view! {
                                                        <Empty class="py-8 border-0 bg-transparent">
                                                            <EmptyDescription class="text-sm">"No gates yet."</EmptyDescription>
                                                        </Empty>
                                                    }.into_any();
                                                }
                                                list.into_iter().map(|g| {
                                                    let is_latest = Some(g.gate_id) == latest_gate_id;
                                                    let g_disc = g.clone();
                                                    let (hdr_cls, body_cls) = match g.status {
                                                        GateStatus::Approved => ("bg-emerald-50", "bg-emerald-50/40"),
                                                        GateStatus::Rejected => ("bg-red-50", "bg-red-50/40"),
                                                        GateStatus::Pending => ("bg-amber-50", "bg-amber-50/30"),
                                                    };
                                                    view! {
                                                        <div class="rounded-lg border border-border overflow-hidden">
                                                            <div class=format!("flex items-center justify-between px-4 py-2.5 text-xs font-medium {hdr_cls}")>
                                                                <span class="font-mono">{format!("Gate #{}", g.number.unwrap_or(1))}</span>
                                                                <span>{g.feedback_date.map(format_datetime_readable).unwrap_or_else(|| "Pending".into())}</span>
                                                                <span>{g.reviewer_name.clone().unwrap_or_else(|| "—".into())}</span>
                                                            </div>
                                                            <div class=format!("p-4 space-y-3 {body_cls}")>
                                                                <p class="text-[10px] font-semibold uppercase tracking-wider text-muted-foreground">"GATE FEEDBACK"</p>
                                                                <p class="text-sm text-foreground">
                                                                    {g.feedback_text.clone().unwrap_or_else(|| "Awaiting the client’s decision.".into())}
                                                                </p>
                                                                {(!g.feedback_images.is_empty()).then(|| view! {
                                                                    <div class="flex flex-wrap gap-2">
                                                                        {g.feedback_images.iter().map(|img| {
                                                                            let src = img.image_src.clone();
                                                                            let src_click = src.clone();
                                                                            view! {
                                                                                <img
                                                                                    src=src alt="Feedback attachment"
                                                                                    class="h-16 w-16 rounded object-cover border border-border cursor-pointer"
                                                                                    on:click=move |_| lightbox_src.set(Some(src_click.clone()))
                                                                                />
                                                                            }
                                                                        }).collect_view()}
                                                                    </div>
                                                                })}
                                                                <div class="flex items-center justify-between pt-1 text-xs text-muted-foreground">
                                                                    <span>
                                                                        {if g.discussion_count == 0 {
                                                                            "No further comments".to_string()
                                                                        } else {
                                                                            format!("{} further comment(s)", g.discussion_count)
                                                                        }}
                                                                    </span>
                                                                    <Button
                                                                        variant=ButtonVariant::Outline size=ButtonSize::Sm class="h-7 px-2.5"
                                                                        attr:r#type="button"
                                                                        on:click=move |_| {
                                                                            disc_text.set(String::new());
                                                                            clear_disc_files();
                                                                            discussion_gate.set(Some((g_disc.clone(), is_latest)));
                                                                        }
                                                                    >"Comment"</Button>
                                                                </div>
                                                            </div>
                                                        </div>
                                                    }
                                                }).collect_view().into_any()
                                            }}
                                        </div>
                                        <DialogFooter class="mt-2">
                                            <Button variant=ButtonVariant::Outline attr:r#type="button" on:click=move |_| history_open.set(false)>"Cancel"</Button>
                                        </DialogFooter>
                                    </div>
                                </Modal>
                            </div>
                        }.into_any()
                    }
                }}
            </Suspense>

            // Give Feedback Modal (Approve / Decline)
            <Modal
                open=Signal::derive(move || give_decision.get().is_some())
                on_close=Callback::new(move |()| { clear_fb_files(); give_decision.set(None); })
            >
                {move || give_decision.get().map(|(_, decision)| {
                    let is_approve = decision == GateStatus::Approved;
                    view! {
                        <div class="space-y-4">
                            <div>
                                <DialogTitle>{if is_approve { "Approve Gate Feedback" } else { "Decline Gate Feedback" }}</DialogTitle>
                                <DialogDescription class="text-sm">"Place your feedback comment and optional image attachments."</DialogDescription>
                            </div>

                            <div>
                                <div class="flex items-center justify-between mb-1">
                                    <Label class="mb-0">{if is_approve { "Approval Comment" } else { "Rejection Feedback" }}</Label>
                                    <label class="inline-flex items-center gap-1.5 text-xs text-muted-foreground cursor-pointer">
                                        <input
                                            type="checkbox"
                                            prop:checked=move || skip_fb.get()
                                            on:change=move |ev| skip_fb.set(event_target_checked(&ev))
                                        />
                                        <span>"I don’t want to give feedback"</span>
                                    </label>
                                </div>
                                {move || {
                                    let placeholder = if skip_fb.get() {
                                        "Feedback skipped (\"I don't want to give feedback\" is checked)"
                                    } else if is_approve {
                                        "Write your feedback or review for approving this gate..."
                                    } else {
                                        "Write your feedback or review for declining this gate..."
                                    };
                                    view! {
                                        <Textarea value=fb_text rows=4 disabled=Signal::derive(move || skip_fb.get()) placeholder=placeholder />
                                    }
                                }}
                            </div>

                            <Show when=move || !skip_fb.get()>
                                <div>
                                    <label class="inline-flex items-center gap-2 rounded-md border border-input px-3 py-1.5 text-xs font-medium hover:bg-muted cursor-pointer">
                                        <Icon icon=i::LuImage width="14" height="14" />
                                        <span>"Attach Images (JPG, PNG, WebP · Max 5MB)"</span>
                                        <input type="file" accept="image/jpeg,image/png,image/webp" multiple class="hidden" on:change=move |ev| append_image_files(ev, false) />
                                    </label>
                                    <div class="mt-2 flex flex-wrap gap-2">
                                        {move || fb_files.get().into_iter().enumerate().map(|(idx, (_, url))| view! {
                                            <div class="relative">
                                                {url.map(|u| view! { <img src=u alt="Preview" class="h-14 w-14 rounded object-cover border border-border" /> })}
                                                <button
                                                    type="button"
                                                    class="absolute -right-1 -top-1 rounded-full bg-destructive p-0.5 text-white cursor-pointer"
                                                    on:click=move |_| fb_files.update(|list| {
                                                        if idx < list.len() {
                                                            if let Some(u) = &list[idx].1 { revoke_object_url(u); }
                                                            list.remove(idx);
                                                        }
                                                    })
                                                >
                                                    <Icon icon=i::LuX width="10" height="10" />
                                                </button>
                                            </div>
                                        }).collect_view()}
                                    </div>
                                </div>
                            </Show>

                            <DialogFooter class="mt-2 pt-2">
                                <Button variant=ButtonVariant::Outline attr:r#type="button" on:click=move |_| { clear_fb_files(); give_decision.set(None); }>"Cancel"</Button>
                                <Button
                                    variant=if is_approve { ButtonVariant::Success } else { ButtonVariant::Destructive }
                                    attr:r#type="button" attr:disabled=move || fb_busy.get()
                                    on:click=on_submit_decision
                                >
                                    {move || if fb_busy.get() { "Submitting…" } else if is_approve { "Approve Stage Gate" } else { "Decline Stage Gate" }}
                                </Button>
                            </DialogFooter>
                        </div>
                    }
                })}
            </Modal>

            // Gate Discussion Modal
            <Modal
                open=Signal::derive(move || discussion_gate.get().is_some())
                on_close=Callback::new(move |()| { clear_disc_files(); discussion_gate.set(None); })
                max_width="max-w-xl"
            >
                {move || discussion_gate.get().map(|(_, can_comment)| view! {
                    <div class="space-y-4">
                        <div>
                            <DialogTitle>"Gate Discussion"</DialogTitle>
                            <DialogDescription class="text-sm">
                                {if can_comment {
                                    "Further comments from the client and the project team."
                                } else {
                                    "Further comments from the client and the project team. New comments are only allowed on the latest gate."
                                }}
                            </DialogDescription>
                        </div>

                        <div class="max-h-72 overflow-y-auto space-y-3 border border-border rounded-md p-3">
                            <Suspense fallback=|| view! { <p class="text-xs text-muted-foreground">"Loading comments…"</p> }>
                                {move || match disc_comments.get() {
                                    None => view! { <p class="text-xs text-muted-foreground">"Loading comments…"</p> }.into_any(),
                                    Some(Err(_)) => view! { <p class="text-xs text-destructive">"Failed to load the discussion."</p> }.into_any(),
                                    Some(Ok(list)) if list.is_empty() => view! { <p class="text-xs text-muted-foreground">"No further comments yet."</p> }.into_any(),
                                    Some(Ok(list)) => list.into_iter().map(|c| view! {
                                        <div class="rounded-md bg-muted/40 p-3 space-y-1.5">
                                            <div class="flex items-center justify-between text-xs">
                                                <span class="font-semibold text-foreground">{c.author_name}</span>
                                                <span class="text-muted-foreground">{format_datetime_readable(c.creation_date)}</span>
                                            </div>
                                            <p class="text-sm text-foreground whitespace-pre-wrap">{c.description}</p>
                                            {(!c.images.is_empty()).then(|| view! {
                                                <div class="flex flex-wrap gap-2 pt-1">
                                                    {c.images.into_iter().map(|img| {
                                                        let s = img.image_src.clone();
                                                        let s_click = s.clone();
                                                        view! {
                                                            <img src=s alt="Attachment" class="h-14 w-14 rounded object-cover cursor-pointer" on:click=move |_| lightbox_src.set(Some(s_click.clone())) />
                                                        }
                                                    }).collect_view()}
                                                </div>
                                            })}
                                        </div>
                                    }).collect_view().into_any(),
                                }}
                            </Suspense>
                        </div>

                        {can_comment.then(|| view! {
                            <div class="space-y-2">
                                <Textarea value=disc_text rows=3 placeholder="Add a comment…" />
                                <div class="flex items-center justify-between">
                                    <label class="inline-flex items-center gap-1.5 rounded border border-input px-2.5 py-1.5 text-xs hover:bg-muted cursor-pointer">
                                        <Icon icon=i::LuImage width="13" height="13" />
                                        <span>"Attach Images"</span>
                                        <input type="file" accept="image/jpeg,image/png,image/webp" multiple class="hidden" on:change=move |ev| append_image_files(ev, true) />
                                    </label>
                                    <Button size=ButtonSize::Sm attr:r#type="button" attr:disabled=move || disc_busy.get() on:click=on_post_discussion>
                                        {move || if disc_busy.get() { "Posting…" } else { "Post Comment" }}
                                    </Button>
                                </div>
                            </div>
                        })}

                        <DialogFooter class="mt-2">
                            <Button variant=ButtonVariant::Outline attr:r#type="button" on:click=move |_| { clear_disc_files(); discussion_gate.set(None); }>"Close"</Button>
                        </DialogFooter>
                    </div>
                })}
            </Modal>

            <ImageLightbox src=lightbox_src />
        </AppShell>
    }
}
