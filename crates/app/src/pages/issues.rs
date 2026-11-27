use crate::api::{create_issue_fn, get_project_name_fn, list_issues_fn};
use crate::shell::{AppShell, BreadcrumbItem, use_breadcrumbs};
#[cfg(target_arch = "wasm32")]
use crate::ui::create_file_object_url;
use crate::ui::{
    Alert, AlertVariant, BackLink, Badge, BadgeVariant, Button, ButtonSize, ButtonVariant, Card,
    CardContent, ConfirmationModal, DialogDescription, DialogFooter, DialogHeader, DialogTitle,
    Divider, Empty, EmptyDescription, FormField, ImageLightbox, Input, Label, Modal, PageHeader,
    PageSubtitle, PageTitle, SelectNative, Textarea, format_issue_datetime,
    from_datetime_local_input, revoke_object_url, upload_image_files, use_toast,
};
use domain::{
    IssueCreateInput, IssueDto, IssueStatus, IssueStepInput, IssueUrgency, bug_type_label,
    field_validation_errors,
};
use garde::Validate;
use icondata as i;
use leptos::prelude::*;
use leptos_icons::Icon;
use leptos_router::hooks::use_params_map;
use std::collections::HashMap;
use uuid::Uuid;

#[derive(Clone, Copy, PartialEq, Eq)]
enum UrgencySort {
    Desc,
    Asc,
    None,
}

#[derive(Clone)]
struct DraftStep {
    id: u64,
    description: String,
    file: Option<web_sys::File>,
    preview_url: Option<String>,
}

#[component]
pub fn IssuesPage() -> impl IntoView {
    let toast = use_toast();
    let bc = use_breadcrumbs();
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
                    label: "Issues".to_string(),
                    href: None,
                },
            ]);
        }
    });

    let reload = RwSignal::new(0u32);
    let issues_res = Resource::new(
        move || (project_id.get(), reload.get()),
        |(pid, _)| async move {
            match pid {
                Some(id) => list_issues_fn(id).await,
                None => Err(ServerFnError::new("Invalid project ID")),
            }
        },
    );

    let active_tab = RwSignal::new(IssueStatus::Unlinked);
    let urgency_filter = RwSignal::new(None::<IssueUrgency>);
    let urgency_filter_str = RwSignal::new(String::new());
    let urgency_sort = RwSignal::new(UrgencySort::Desc);
    let page = RwSignal::new(1usize);

    let details_issue = RwSignal::new(None::<IssueDto>);
    let lightbox_src = RwSignal::new(None::<String>);

    // Report Issue modal
    let report_open = RwSignal::new(false);
    let discard_open = RwSignal::new(false);
    let f_name = RwSignal::new(String::new());
    let f_type = RwSignal::new(String::new());
    let f_specific = RwSignal::new(String::new());
    let f_urgency = RwSignal::new(String::new());
    let f_desc = RwSignal::new(String::new());
    let f_env = RwSignal::new(String::new());
    let f_time = RwSignal::new(String::new());
    let f_steps = RwSignal::new_local(Vec::<DraftStep>::new());
    let next_step_id = RwSignal::new(3u64);
    let f_dirty = RwSignal::new(false);
    let f_errors = RwSignal::new(HashMap::<String, String>::new());
    let f_submitting = RwSignal::new(false);

    let mark_dirty = Callback::new(move |_: String| f_dirty.set(true));
    let field_err = move |k: &'static str| Signal::derive(move || f_errors.get().get(k).cloned());
    let has_err = move |k: &'static str| Signal::derive(move || f_errors.get().contains_key(k));

    let cleanup_step_previews = move || {
        f_steps.with_untracked(|steps| {
            for s in steps {
                if let Some(url) = &s.preview_url {
                    revoke_object_url(url);
                }
            }
        });
    };

    on_cleanup(move || {
        cleanup_step_previews();
    });

    let open_report = move |_| {
        cleanup_step_previews();
        f_name.set(String::new());
        f_type.set(String::new());
        f_specific.set(String::new());
        f_urgency.set(String::new());
        f_desc.set(String::new());
        f_env.set(String::new());
        f_time.set(String::new());
        f_steps.set(vec![
            DraftStep {
                id: 1,
                description: String::new(),
                file: None,
                preview_url: None,
            },
            DraftStep {
                id: 2,
                description: String::new(),
                file: None,
                preview_url: None,
            },
        ]);
        next_step_id.set(3);
        f_dirty.set(false);
        f_errors.set(HashMap::new());
        report_open.set(true);
    };

    let request_close_report = Callback::new(move |()| {
        if f_dirty.get_untracked() && !f_submitting.get_untracked() {
            discard_open.set(true);
        } else {
            cleanup_step_previews();
            report_open.set(false);
        }
    });

    let on_submit_issue = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some(pid) = project_id.get_untracked() else {
            return;
        };

        let urgency_opt = match f_urgency.get_untracked().as_str() {
            "low" => Some(IssueUrgency::Low),
            "medium" => Some(IssueUrgency::Medium),
            "high" => Some(IssueUrgency::High),
            _ => None,
        };
        let mut errs = HashMap::new();
        if urgency_opt.is_none() {
            errs.insert(
                "urgency".to_string(),
                "Priority level is required".to_string(),
            );
        }
        let issue_type = f_type.get_untracked();
        if issue_type.is_empty() {
            errs.insert(
                "issue_type".to_string(),
                "Issue type is required".to_string(),
            );
        }
        if !errs.is_empty() {
            f_errors.set(errs);
            return;
        }

        let steps_snapshot = f_steps.get_untracked();
        let pre_input = IssueCreateInput {
            project_id: pid,
            name: f_name.get_untracked(),
            issue_type: issue_type.clone(),
            specific_type: f_specific.get_untracked(),
            urgency: urgency_opt.unwrap(),
            description: f_desc.get_untracked(),
            system_env: f_env.get_untracked(),
            time_of_error: from_datetime_local_input(&f_time.get_untracked()),
            steps: steps_snapshot
                .iter()
                .map(|s| IssueStepInput {
                    description: s.description.clone(),
                    image: None,
                })
                .collect(),
        };
        if let Err(rep) = pre_input.validate() {
            f_errors.set(field_validation_errors(&rep));
            return;
        }
        f_errors.set(HashMap::new());
        f_submitting.set(true);

        let issue_name = pre_input.name.clone();
        leptos::task::spawn_local(async move {
            let mut final_steps = Vec::new();
            if issue_type != "feature_request" {
                for step in steps_snapshot {
                    let img_url = if let Some(file) = step.file {
                        match upload_image_files(&[file], "issues").await {
                            Ok(res) => res.urls.into_iter().next(),
                            Err(msg) => {
                                toast.error("Upload Failed", msg);
                                f_submitting.set(false);
                                return;
                            }
                        }
                    } else {
                        None
                    };
                    if !step.description.trim().is_empty() || img_url.is_some() {
                        final_steps.push(IssueStepInput {
                            description: step.description,
                            image: img_url,
                        });
                    }
                }
            }

            let mut final_input = pre_input;
            final_input.steps = final_steps;

            match create_issue_fn(final_input).await {
                Ok(_) => {
                    toast.success(
                        "Issue Reported",
                        format!("\"{issue_name}\" has been reported successfully."),
                    );
                    cleanup_step_previews();
                    report_open.set(false);
                    reload.update(|n| *n += 1);
                }
                Err(e) => toast.error("Failed to Report Issue", e.to_string()),
            }
            f_submitting.set(false);
        });
    };

    view! {
        <AppShell>
            {move || {
                let back = project_id.get().map(|id| format!("/projects/{id}")).unwrap_or_else(|| "/projects".into());
                view! { <BackLink href=back /> }
            }}

            <div class="space-y-6">
                <PageHeader class="items-end">
                    <div>
                        <PageTitle>"Issue Reporting"</PageTitle>
                        <PageSubtitle>"View the client-specified issues that need to be resolved in the project."</PageSubtitle>
                    </div>
                    <Button attr:r#type="button" on:click=open_report>
                        <Icon icon=i::LuPlus width="16" height="16" />
                        <span>"New Issue"</span>
                    </Button>
                </PageHeader>

                <Suspense fallback=|| view! { <div class="py-12 text-sm text-muted-foreground">"Loading issues…"</div> }>
                    {move || match issues_res.get() {
                        None => view! { <div class="py-12 text-sm text-muted-foreground">"Loading issues…"</div> }.into_any(),
                        Some(Err(_)) => view! {
                            <Alert variant=AlertVariant::Destructive>
                                "Failed to load issues. Please refresh the page to try again."
                            </Alert>
                        }.into_any(),
                        Some(Ok(all_issues)) => {
                            let unlinked_count = all_issues.iter().filter(|x| x.status == IssueStatus::Unlinked).count();
                            let urgent_count = all_issues.iter().filter(|x| x.urgency == IssueUrgency::High && x.status != IssueStatus::Resolved).count();
                            let resolved_count = all_issues.iter().filter(|x| x.status == IssueStatus::Resolved).count();

                            let tab = active_tab.get();
                            let tab_issues: Vec<IssueDto> = all_issues
                                .iter()
                                .filter(|x| x.status == tab)
                                .cloned()
                                .collect();
                            let total_in_tab = tab_issues.len();

                            let uf = urgency_filter.get();
                            let mut filtered: Vec<IssueDto> = tab_issues
                                .into_iter()
                                .filter(|x| uf.is_none_or(|u| x.urgency == u))
                                .collect();

                            match urgency_sort.get() {
                                UrgencySort::Desc => filtered.sort_by_key(|a| std::cmp::Reverse(a.urgency.weight())),
                                UrgencySort::Asc => filtered.sort_by_key(|a| a.urgency.weight()),
                                UrgencySort::None => {}
                            }

                            let filtered_len = filtered.len();
                            let per_page = 5usize;
                            let total_pages = filtered_len.div_ceil(per_page).max(1);
                            let valid_page = page.get().clamp(1, total_pages);
                            let start = (valid_page - 1) * per_page;
                            let end = (start + per_page).min(filtered_len);
                            let slice = filtered[start..end].to_vec();

                            view! {
                                <div class="space-y-6">
                                    // 3 metric cards
                                    <div class="grid grid-cols-1 sm:grid-cols-3 gap-4">
                                        {[
                                            ("Unlinked Issues", unlinked_count, "text-brand-500"),
                                            ("Highly Urgent Issues", urgent_count, "text-red-600"),
                                            ("Issues Resolved", resolved_count, "text-green-600"),
                                        ].into_iter().map(|(label, count, color)| view! {
                                            <Card>
                                                <CardContent>
                                                    <p class="text-xs font-medium text-muted-foreground">{label}</p>
                                                    <p class=format!("mt-2 text-3xl font-semibold {color}")>{count}</p>
                                                </CardContent>
                                            </Card>
                                        }).collect_view()}
                                    </div>

                                    // Tabs
                                    <div class="flex items-center gap-2 border-b border-border">
                                        {[
                                            (IssueStatus::Unlinked, "Unlinked Issues"),
                                            (IssueStatus::Linked, "Linked Issues"),
                                            (IssueStatus::Resolved, "Resolved Issues"),
                                        ].into_iter().map(|(st, lbl)| {
                                            let active = move || active_tab.get() == st;
                                            view! {
                                                <button
                                                    type="button"
                                                    class=move || format!(
                                                        "px-4 py-2.5 text-sm font-medium border-b-2 -mb-px transition-colors cursor-pointer {}",
                                                        if active() {
                                                            "border-brand-600 text-brand-600"
                                                        } else {
                                                            "border-transparent text-muted-foreground hover:text-foreground"
                                                        }
                                                    )
                                                    on:click=move |_| {
                                                        active_tab.set(st);
                                                        page.set(1);
                                                    }
                                                >
                                                    {lbl}
                                                </button>
                                            }
                                        }).collect_view()}
                                    </div>

                                    // IssueBox
                                    <Card>
                                        <CardContent class="space-y-4">
                                            <div class="flex flex-wrap items-center justify-between gap-3">
                                                <Badge variant=BadgeVariant::Brand>
                                                    {format!("{filtered_len} / {total_in_tab}")}
                                                </Badge>
                                                <div class="flex items-center gap-2">
                                                    <SelectNative
                                                        value=urgency_filter_str
                                                        class="h-8 w-auto py-1 text-xs"
                                                        on_change_cb=Callback::new(move |val: String| {
                                                            urgency_filter.set(match val.as_str() {
                                                                "high" => Some(IssueUrgency::High),
                                                                "medium" => Some(IssueUrgency::Medium),
                                                                "low" => Some(IssueUrgency::Low),
                                                                _ => None,
                                                            });
                                                            page.set(1);
                                                        })
                                                    >
                                                        <option value="">"All Urgencies"</option>
                                                        <option value="high">"High Urgency"</option>
                                                        <option value="medium">"Medium Urgency"</option>
                                                        <option value="low">"Low Urgency"</option>
                                                    </SelectNative>
                                                    <Button
                                                        variant=ButtonVariant::Outline
                                                        size=ButtonSize::Sm
                                                        attr:r#type="button"
                                                        on:click=move |_| {
                                                            urgency_sort.update(|s| {
                                                                *s = match *s {
                                                                    UrgencySort::Desc => UrgencySort::Asc,
                                                                    UrgencySort::Asc => UrgencySort::None,
                                                                    UrgencySort::None => UrgencySort::Desc,
                                                                };
                                                            });
                                                        }
                                                    >
                                                        {move || match urgency_sort.get() {
                                                            UrgencySort::Desc => view! {
                                                                <span class="text-red-600"><Icon icon=i::LuArrowDown width="13" height="13" /></span>
                                                                <span>"Urgency: High → Low"</span>
                                                            }.into_any(),
                                                            UrgencySort::Asc => view! {
                                                                <span class="text-green-600"><Icon icon=i::LuArrowUp width="13" height="13" /></span>
                                                                <span>"Urgency: Low → High"</span>
                                                            }.into_any(),
                                                            UrgencySort::None => view! {
                                                                <span>"Urgency: Default"</span>
                                                            }.into_any(),
                                                        }}
                                                    </Button>
                                                </div>
                                            </div>

                                            {if slice.is_empty() {
                                                view! {
                                                    <Empty class="border-0 bg-transparent py-10">
                                                        <EmptyDescription class="text-sm">
                                                            "No issues match the selected urgency criteria."
                                                        </EmptyDescription>
                                                    </Empty>
                                                }.into_any()
                                            } else {
                                                view! {
                                                    <div class="space-y-2.5">
                                                        {slice.into_iter().map(|issue| {
                                                            let issue_click = issue.clone();
                                                            let dot_cls = match issue.urgency {
                                                                IssueUrgency::High => "bg-red-600",
                                                                IssueUrgency::Medium => "bg-orange-500",
                                                                IssueUrgency::Low => "bg-yellow-600",
                                                            };
                                                            view! {
                                                                <div
                                                                    class="flex items-center justify-between gap-4 rounded-md border border-border p-4 hover:bg-brand-10/60 cursor-pointer transition-colors"
                                                                    on:click=move |_| details_issue.set(Some(issue_click.clone()))
                                                                >
                                                                    <div class="flex items-start gap-3 min-w-0">
                                                                        {(issue.status != IssueStatus::Resolved).then(|| view! {
                                                                            <span class=format!("mt-1.5 h-2.5 w-2.5 shrink-0 rounded-full {dot_cls}")></span>
                                                                        })}
                                                                        <div class="min-w-0">
                                                                            <p class="text-sm font-semibold text-foreground truncate">{issue.name.clone()}</p>
                                                                            <p class="text-xs text-muted-foreground mt-0.5">
                                                                                {format!(
                                                                                    "{} • Reported By {} on {}",
                                                                                    bug_type_label(&issue.issue_type),
                                                                                    issue.reporter_name,
                                                                                    format_issue_datetime(issue.reported_at)
                                                                                )}
                                                                            </p>
                                                                        </div>
                                                                    </div>
                                                                    {issue.linked_ticket_name.clone().map(|tname| view! {
                                                                        <Badge variant=BadgeVariant::Brand class="shrink-0">{tname}</Badge>
                                                                    })}
                                                                </div>
                                                            }
                                                        }).collect_view()}
                                                    </div>
                                                }.into_any()
                                            }}

                                            <Divider />
                                            <div class="flex items-center justify-between text-xs text-muted-foreground">
                                                <span>{format!("Page {valid_page} of {total_pages}")}</span>
                                                <div class="flex gap-2">
                                                    <Button
                                                        variant=ButtonVariant::Outline
                                                        size=ButtonSize::Sm
                                                        class="h-7 px-2.5"
                                                        attr:r#type="button"
                                                        attr:disabled=valid_page <= 1
                                                        on:click=move |_| page.update(|p| *p = (*p).saturating_sub(1).max(1))
                                                    >"Previous"</Button>
                                                    <Button
                                                        variant=ButtonVariant::Outline
                                                        size=ButtonSize::Sm
                                                        class="h-7 px-2.5"
                                                        attr:r#type="button"
                                                        attr:disabled=valid_page >= total_pages
                                                        on:click=move |_| page.update(|p| *p = (*p + 1).min(total_pages))
                                                    >"Next"</Button>
                                                </div>
                                            </div>
                                        </CardContent>
                                    </Card>
                                </div>
                            }.into_any()
                        }
                    }}
                </Suspense>
            </div>

            // Issue Details Modal
            <Modal
                open=Signal::derive(move || details_issue.get().is_some())
                on_close=Callback::new(move |()| details_issue.set(None))
                max_width="max-w-2xl"
            >
                {move || details_issue.get().map(|iss| {
                    let dot_cls = match iss.urgency {
                        IssueUrgency::High => "bg-red-600",
                        IssueUrgency::Medium => "bg-yellow-500",
                        IssueUrgency::Low => "bg-green-600",
                    };
                    view! {
                        <div class="space-y-4">
                            <DialogHeader class="mb-0">
                                <div>
                                    <p class="text-xs font-semibold uppercase tracking-wider text-muted-foreground">"Issue Details"</p>
                                    <div class="mt-1 flex items-center gap-2">
                                        <span class=format!("h-2.5 w-2.5 rounded-full {dot_cls}")></span>
                                        <DialogTitle>{iss.name.clone()}</DialogTitle>
                                    </div>
                                    <DialogDescription>
                                        {format!("{} • Reported By {} on {}", bug_type_label(&iss.issue_type), iss.reporter_name, format_issue_datetime(iss.reported_at))}
                                    </DialogDescription>
                                </div>
                                {iss.linked_ticket_name.clone().map(|tn| view! {
                                    <Badge variant=BadgeVariant::Default class="shrink-0">{tn}</Badge>
                                })}
                            </DialogHeader>

                            <div class="grid grid-cols-2 gap-4 rounded-md bg-muted/40 p-3 text-xs">
                                <div>
                                    <p class="font-semibold text-muted-foreground">"Time Encountered"</p>
                                    <p class="mt-0.5 text-foreground">
                                        {iss.time_of_error.map(format_issue_datetime).unwrap_or_else(|| "N/A".to_string())}
                                    </p>
                                </div>
                                <div>
                                    <p class="font-semibold text-muted-foreground">"System Environment"</p>
                                    <p class="mt-0.5 text-foreground">
                                        {iss.system_environment.clone().unwrap_or_else(|| "Not specified".to_string())}
                                    </p>
                                </div>
                            </div>

                            <div>
                                <p class="text-xs font-semibold uppercase tracking-wider text-muted-foreground">"Description"</p>
                                <p class="mt-1 text-sm text-foreground whitespace-pre-wrap">
                                    {iss.description.clone().unwrap_or_else(|| "No description provided.".to_string())}
                                </p>
                            </div>

                            {(!iss.steps.is_empty()).then(|| view! {
                                <div>
                                    <p class="text-xs font-semibold uppercase tracking-wider text-muted-foreground mb-2">"Steps to Reproduce"</p>
                                    <div class="space-y-3">
                                        {iss.steps.into_iter().map(|s| view! {
                                            <div class="flex items-start gap-3">
                                                <span class="flex h-6 w-6 shrink-0 items-center justify-center rounded-full bg-brand-500 text-xs font-semibold text-white">
                                                    {s.number}
                                                </span>
                                                <div class="space-y-2 flex-1">
                                                    <p class="text-sm text-foreground">{s.step}</p>
                                                    {s.image.map(|url| {
                                                        let u_click = url.clone();
                                                        view! {
                                                            <img
                                                                src=url
                                                                alt="Step screenshot"
                                                                class="max-h-40 rounded border border-border cursor-pointer hover:opacity-90"
                                                                on:click=move |_| lightbox_src.set(Some(u_click.clone()))
                                                            />
                                                        }
                                                    })}
                                                </div>
                                            </div>
                                        }).collect_view()}
                                    </div>
                                </div>
                            })}

                            <DialogFooter class="mt-2">
                                <Button variant=ButtonVariant::Outline attr:r#type="button" on:click=move |_| details_issue.set(None)>"Close"</Button>
                            </DialogFooter>
                        </div>
                    }
                })}
            </Modal>

            // Report Issue Modal
            <Modal
                open=Signal::derive(move || report_open.get())
                on_close=request_close_report
                max_width="max-w-2xl"
            >
                <div>
                    <DialogTitle>"Report an Issue"</DialogTitle>
                    <form on:submit=on_submit_issue class="mt-4 space-y-4" novalidate>
                        <FormField label="Name" required=true error=field_err("name")>
                            <Input
                                value=f_name
                                placeholder="Issue Name"
                                has_error=has_err("name")
                                on_input_cb=mark_dirty
                                attr:maxlength="60"
                            />
                        </FormField>

                        <div class="grid grid-cols-1 sm:grid-cols-2 gap-4">
                            <FormField label="Type" required=true error=field_err("issue_type")>
                                <SelectNative
                                    value=f_type
                                    has_error=has_err("issue_type")
                                    on_change_cb=mark_dirty
                                >
                                    <option value="">"Select issue type..."</option>
                                    <option value="feature_request">"Feature Request"</option>
                                    <option value="deadlinks">"Deadlinks"</option>
                                    <option value="missing_fields">"Missing Fields"</option>
                                    <option value="not_saving">"Not Saving to Database"</option>
                                    <option value="slow_loading">"Slow Loading"</option>
                                    <option value="other">"Other"</option>
                                </SelectNative>
                            </FormField>
                            <FormField label="Priority" required=true error=field_err("urgency")>
                                <div class="grid grid-cols-3 gap-2">
                                    {[
                                        ("low", "Low", "bg-yellow-500 text-white border-yellow-500"),
                                        ("medium", "Medium", "bg-orange-500 text-white border-orange-500"),
                                        ("high", "High", "bg-red-500 text-white border-red-500"),
                                    ].into_iter().map(|(val, lbl, active_cls)| {
                                        view! {
                                            <button
                                                type="button"
                                                class=move || format!(
                                                    "rounded-md border px-2 py-2 text-xs font-medium cursor-pointer {}",
                                                    if f_urgency.get() == val { active_cls } else { "border-input text-muted-foreground hover:bg-muted" }
                                                )
                                                on:click=move |_| { f_urgency.set(val.to_string()); f_dirty.set(true); }
                                            >
                                                {lbl}
                                            </button>
                                        }
                                    }).collect_view()}
                                </div>
                            </FormField>
                        </div>

                        <Show when=move || f_type.get() == "other">
                            <FormField label="Specific Issue Type" required=true error=field_err("specific_type")>
                                <Input
                                    value=f_specific
                                    placeholder="Please specify the kind of issue you encountered"
                                    has_error=has_err("specific_type")
                                    on_input_cb=mark_dirty
                                    attr:maxlength="60"
                                />
                            </FormField>
                        </Show>

                        <FormField label="Description">
                            <Textarea
                                value=f_desc
                                rows=4
                                placeholder="You may include error messages or any descriptive events that occurred in your experience"
                                on_input_cb=mark_dirty
                                attr:maxlength="300"
                            />
                        </FormField>

                        <div class="grid grid-cols-1 sm:grid-cols-2 gap-4">
                            <FormField label="System Environment">
                                <Input
                                    value=f_env
                                    placeholder="Specify the device used"
                                    on_input_cb=mark_dirty
                                    attr:maxlength="60"
                                />
                            </FormField>
                            <FormField label="Time of Error">
                                <Input
                                    value=f_time
                                    r#type="datetime-local"
                                    on_input_cb=mark_dirty
                                />
                            </FormField>
                        </div>

                        <Show when=move || f_type.get() != "feature_request">
                            <div class="space-y-3">
                                <Label class="mb-0 font-semibold uppercase tracking-wider text-muted-foreground">"Steps to Reproduce"</Label>
                                {move || f_steps.get().into_iter().enumerate().map(|(idx, step)| {
                                    let sid = step.id;
                                    view! {
                                        <div class="rounded-md border border-border p-3 space-y-2">
                                            <div class="flex items-center gap-2">
                                                <span class="flex h-6 w-6 shrink-0 items-center justify-center rounded-full bg-brand-500 text-xs font-semibold text-white">
                                                    {idx + 1}
                                                </span>
                                                <input
                                                    type="text" maxlength="200" placeholder="Describe the action taken..."
                                                    prop:value=step.description.clone()
                                                    on:input=move |ev| {
                                                        let val = event_target_value(&ev);
                                                        f_dirty.set(true);
                                                        f_steps.update(|list| {
                                                            if let Some(s) = list.iter_mut().find(|x| x.id == sid) {
                                                                s.description = val;
                                                            }
                                                        });
                                                    }
                                                    class="flex-1 rounded-md border border-input bg-neutral-surface px-2.5 py-1.5 text-sm focus:outline-none focus:ring-2 focus:ring-ring"
                                                />
                                                <Button
                                                    variant=ButtonVariant::Ghost
                                                    size=ButtonSize::IconXs
                                                    class="text-muted-foreground hover:text-destructive"
                                                    attr:r#type="button"
                                                    attr:title="Remove Step"
                                                    on:click=move |_| {
                                                        f_steps.update(|list| {
                                                            if let Some(pos) = list.iter().position(|x| x.id == sid) {
                                                                if let Some(u) = &list[pos].preview_url {
                                                                    revoke_object_url(u);
                                                                }
                                                                list.remove(pos);
                                                            }
                                                        });
                                                    }
                                                >
                                                    <Icon icon=i::LuTrash2 width="14" height="14" />
                                                </Button>
                                            </div>
                                            <div class="flex items-center gap-3 pl-8">
                                                <label class="inline-flex items-center gap-1.5 rounded border border-input px-2.5 py-1 text-xs text-muted-foreground hover:bg-muted cursor-pointer">
                                                    <Icon icon=i::LuImage width="13" height="13" />
                                                    <span>"Attach Image"</span>
                                                    <input
                                                        type="file"
                                                        accept="image/*"
                                                        class="hidden"
                                                        on:change=move |ev| {
                                                            #[cfg(target_arch = "wasm32")]
                                                            {
                                                                use wasm_bindgen::JsCast;
                                                                if let Some(input) = ev.target().and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok()) {
                                                                    if let Some(file) = input.files().and_then(|fl| fl.get(0)) {
                                                                        if file.size() > crate::ui::MAX_IMAGE_BYTES {
                                                                            toast.error("File Too Large", format!("\"{}\" must be under 5MB.", file.name()));
                                                                            input.set_value("");
                                                                            return;
                                                                        }
                                                                        let preview = create_file_object_url(&file);
                                                                        f_dirty.set(true);
                                                                        f_steps.update(|list| {
                                                                            if let Some(s) = list.iter_mut().find(|x| x.id == sid) {
                                                                                if let Some(old) = &s.preview_url { revoke_object_url(old); }
                                                                                s.file = Some(file);
                                                                                s.preview_url = preview;
                                                                            }
                                                                        });
                                                                    }
                                                                    input.set_value("");
                                                                }
                                                            }
                                                            #[cfg(not(target_arch = "wasm32"))]
                                                            { let _ = ev; }
                                                        }
                                                    />
                                                </label>
                                                {step.preview_url.clone().map(|url| view! {
                                                    <img src=url alt="Preview" class="h-10 w-10 rounded object-cover border border-border" />
                                                })}
                                            </div>
                                        </div>
                                    }
                                }).collect_view()}
                                <Button
                                    variant=ButtonVariant::Link
                                    size=ButtonSize::Sm
                                    class="h-auto p-0 text-xs"
                                    attr:r#type="button"
                                    on:click=move |_| {
                                        let id = next_step_id.get_untracked();
                                        next_step_id.set(id + 1);
                                        f_steps.update(|list| {
                                            if list.len() < 20 {
                                                list.push(DraftStep { id, description: String::new(), file: None, preview_url: None });
                                            }
                                        });
                                    }
                                >
                                    <Icon icon=i::LuPlus width="13" height="13" />
                                    <span>"Add another step"</span>
                                </Button>
                            </div>
                        </Show>

                        <DialogFooter class="mt-2">
                            <Button variant=ButtonVariant::Outline attr:r#type="button" on:click=move |_| request_close_report.run(())>"Cancel"</Button>
                            <Button attr:r#type="submit" attr:disabled=move || f_submitting.get()>
                                {move || if f_submitting.get() { "Reporting…" } else { "Report Bug" }}
                            </Button>
                        </DialogFooter>
                    </form>
                </div>
            </Modal>

            <ConfirmationModal
                open=Signal::derive(move || discard_open.get())
                title="Discard Unsaved Issue Report?"
                description="You have entered information for this issue report. Are you sure you want to discard your changes?"
                cancel_label="Keep Editing"
                confirm_label="Discard Changes"
                destructive=true
                on_cancel=Callback::new(move |()| discard_open.set(false))
                on_confirm=Callback::new(move |()| {
                    discard_open.set(false);
                    cleanup_step_previews();
                    report_open.set(false);
                })
            />

            <ImageLightbox src=lightbox_src />
        </AppShell>
    }
}
