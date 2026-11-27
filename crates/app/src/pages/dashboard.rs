use crate::api::get_dashboard_data_fn;
use crate::shell::{AppShell, use_auth};
use crate::ui::{
    Alert, AlertVariant, Badge, BadgeSize, BadgeVariant, Button, ButtonSize, ButtonVariant, Card,
    CardDescription, CardHeader, CardTitle, DialogHeader, DialogTitle, Modal, PageSubtitle,
    PageTitle, Table, TableBody, TableCell, TableHead, TableHeader, TableRow, format_time_left,
};
use domain::{
    ActivitySparklinesDto, DashboardRole, DashboardTicketDto, IssueStatsDto, PendingContractDto,
    TicketStatus,
};
use icondata as i;
use leptos::prelude::*;
use leptos_icons::Icon;
use leptos_router::hooks::use_navigate;

#[component]
pub fn DashboardPage() -> impl IntoView {
    let auth = use_auth();
    let data = Resource::new(|| (), |_| async move { get_dashboard_data_fn().await });
    let loading = || view! { <div class="py-12 text-sm text-muted-foreground">"Loading..."</div> };

    view! {
        <AppShell>
            <Suspense fallback=loading>
                {move || match data.get() {
                    None => loading().into_any(),
                    Some(Err(_)) => view! {
                        <Alert variant=AlertVariant::Destructive>"Failed to load your dashboard. Please try again."</Alert>
                    }.into_any(),
                    Some(Ok(dash)) => {
                        let is_client = dash.role == DashboardRole::Client;
                        let show_tickets = matches!(dash.role, DashboardRole::Staff | DashboardRole::Owner);
                        let show_contracts = matches!(dash.role, DashboardRole::Client | DashboardRole::Owner);
                        let first_name = auth.profile.get().map(|p| p.first_name).unwrap_or_default();

                        view! {
                            <div class="space-y-8">
                                <div>
                                    <PageTitle>
                                        {if is_client { format!("Welcome Back, {first_name}") } else { "Personal Dashboard".to_string() }}
                                    </PageTitle>
                                    <PageSubtitle>
                                        {if is_client { "Review your active contracts." } else { "Review your active workload and watched developments." }}
                                    </PageSubtitle>
                                </div>

                                {show_tickets.then(|| view! {
                                    <div class="space-y-8">
                                        <ActivitySparklines sparklines=dash.sparklines.clone() issue_stats=dash.issue_stats.clone() />
                                        <TicketsBoard title="My Tickets" modal_title="My Tickets" is_watched=false tickets=dash.my_tickets.clone() />
                                        <TicketsBoard title="Watching" modal_title="Watching Tickets" is_watched=true tickets=dash.watched_tickets.clone() />
                                    </div>
                                })}

                                {show_contracts.then(|| view! { <PendingContracts contracts=dash.contracts.clone() /> })}
                            </div>
                        }.into_any()
                    }
                }}
            </Suspense>
        </AppShell>
    }
}

#[component]
fn DonutStatCard(
    title: &'static str,
    subtitle: &'static str,
    segments: Vec<(&'static str, usize, &'static str)>,
    legend: Vec<(String, &'static str)>,
) -> impl IntoView {
    let total: usize = segments.iter().map(|(_, v, _)| *v).sum();
    let circumference = 2.0 * std::f64::consts::PI * 38.0_f64;
    let mut offset = 0.0_f64;
    let arcs: Vec<_> = if total == 0 {
        vec![("No issues", 100.0, "#EEEEEC", 0.0)]
    } else {
        segments
            .into_iter()
            .filter(|(_, count, _)| *count > 0)
            .map(|(label, count, color)| {
                let pct = (count as f64 / total as f64) * 100.0;
                let start = offset;
                offset += pct;
                (label, pct, color, start)
            })
            .collect()
    };

    view! {
        <Card class="p-5 flex flex-col justify-between">
            <div>
                <CardTitle class="text-sm leading-snug">{title}</CardTitle>
                <CardDescription class="mt-0.5">{subtitle}</CardDescription>
            </div>
            <div class="my-3 relative flex items-center justify-center h-28 w-28 mx-auto">
                <svg viewBox="0 0 100 100" class="h-28 w-28 -rotate-90">
                    {arcs.into_iter().map(|(label, pct, color, start_pct)| {
                        let dash = (pct / 100.0) * circumference;
                        let dash_offset = -(start_pct / 100.0) * circumference;
                        view! {
                            <circle
                                cx="50" cy="50" r="38" fill="transparent" stroke=color stroke-width="14"
                                stroke-dasharray=format!("{dash:.2} {circumference:.2}")
                                stroke-dashoffset=format!("{dash_offset:.2}")
                            >
                                <title>{format!("{label}: {pct:.0}%")}</title>
                            </circle>
                        }
                    }).collect_view()}
                </svg>
                <div class="absolute inset-0 flex flex-col items-center justify-center text-center">
                    <span class="text-lg font-semibold text-foreground">{total}</span>
                    <span class="text-[10px] text-muted-foreground">{if total == 0 { "No issues" } else { "Total" }}</span>
                </div>
            </div>
            <div class="flex items-center justify-center gap-3 text-xs text-muted-foreground">
                {legend.into_iter().map(|(lbl, dot)| view! {
                    <span class="inline-flex items-center gap-1">
                        <span class=format!("h-2 w-2 rounded-full {dot}")></span>
                        {lbl}
                    </span>
                }).collect_view()}
            </div>
        </Card>
    }
}

#[component]
fn ActivitySparklines(
    sparklines: Option<ActivitySparklinesDto>,
    issue_stats: Option<IssueStatsDto>,
) -> impl IntoView {
    let stats = issue_stats.unwrap_or(IssueStatsDto {
        high: 0,
        medium: 0,
        low: 0,
        assigned: 0,
        unassigned: 0,
    });
    let sp = sparklines.unwrap_or(ActivitySparklinesDto {
        weekly_velocity: domain::WeeklyVelocityDto {
            value: 0,
            change: "—".to_string(),
            change_positive: false,
            daily: [0; 7],
        },
        risk_factor: "Low".to_string(),
        upcoming_deadlines: domain::UpcomingDeadlinesDto {
            today_count: 0,
            this_week_count: 0,
            this_month_count: 0,
            urgency_label: "All clear".to_string(),
            is_urgent: false,
        },
    });

    let is_low_risk = sp.risk_factor == "Low";
    let change_cls = if sp.weekly_velocity.change == "—" {
        "text-muted-foreground"
    } else if sp.weekly_velocity.change_positive {
        "text-emerald-600"
    } else {
        "text-destructive"
    };
    let daily = sp.weekly_velocity.daily;
    let max_val = daily.iter().copied().max().unwrap_or(1).max(1) as f64;
    let days = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

    view! {
        <div class="grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-4">
            <DonutStatCard
                title="Issues by Severity"
                subtitle="All reported issues by urgency level"
                segments=vec![("Low", stats.low, "#CFC2D4"), ("Medium", stats.medium, "#AE87BB"), ("High", stats.high, "#6B1FA8")]
                legend=vec![
                    (format!("Low ({})", stats.low), "bg-brand-100"),
                    (format!("Med ({})", stats.medium), "bg-brand-200"),
                    (format!("High ({})", stats.high), "bg-brand-500"),
                ]
            />

            <DonutStatCard
                title="Assigned vs Unassigned"
                subtitle="Issues linked to a ticket or unassigned"
                segments=vec![("Assigned", stats.assigned, "#6B1FA8"), ("Unassigned", stats.unassigned, "#AE87BB")]
                legend=vec![
                    (format!("Assigned ({})", stats.assigned), "bg-brand-500"),
                    (format!("Unassigned ({})", stats.unassigned), "bg-brand-200"),
                ]
            />

            // Weekly Velocity (weekday bar sparkline with tooltips)
            <Card class="p-5 flex flex-col justify-between">
                <div class="flex items-baseline justify-between">
                    <span class="text-[11px] font-semibold uppercase tracking-wider text-muted-foreground">"WEEKLY VELOCITY"</span>
                    <span class=format!("text-xs font-semibold {change_cls}")>{sp.weekly_velocity.change.clone()}</span>
                </div>
                <h2 class="mt-1 text-3xl font-light text-foreground">{sp.weekly_velocity.value}</h2>
                <div class="mt-3 grid grid-cols-7 items-end gap-1.5 h-20 pt-2 w-full">
                    {daily.into_iter().enumerate().map(|(idx, val)| {
                        let pct = if val == 0 { 8.0 } else { (val as f64 / max_val * 100.0).max(18.0) };
                        let bar_cls = if val == 0 {
                            "w-full rounded-t bg-brand-100/60 transition-all"
                        } else {
                            "w-full rounded-t bg-brand-500 hover:bg-brand-600 transition-all"
                        };
                        view! {
                            <div class="flex flex-col items-center justify-end h-full gap-1" title=format!("{}: {} completed", days[idx], val)>
                                <div class="w-full flex-1 flex items-end">
                                    <div class=bar_cls style=format!("height: {pct:.0}%;")></div>
                                </div>
                                <span class="text-[10px] font-mono text-muted-foreground">{days[idx]}</span>
                            </div>
                        }
                    }).collect_view()}
                </div>
            </Card>

            // Risk Factor & Upcoming Deadlines
            <div class="flex flex-col gap-3">
                <Card class="flex-1 p-4 flex items-center justify-between">
                    <div>
                        <p class="text-xs font-medium text-muted-foreground">"Risk Factor"</p>
                        <p class=format!("mt-1 text-xl font-semibold {}", if is_low_risk { "text-emerald-700" } else { "text-red-700" })>
                            {sp.risk_factor.clone()}
                        </p>
                    </div>
                    <div class=format!(
                        "flex h-10 w-10 items-center justify-center rounded-full {}",
                        if is_low_risk { "bg-emerald-100 text-emerald-700" } else { "bg-red-100 text-red-700" }
                    )>
                        {if is_low_risk {
                            view! { <Icon icon=i::LuCircleCheck width="20" height="20" /> }.into_any()
                        } else {
                            view! { <Icon icon=i::LuTriangleAlert width="20" height="20" /> }.into_any()
                        }}
                    </div>
                </Card>

                <Card class="flex-1 p-4">
                    <div class="flex items-center justify-between">
                        <p class="text-xs font-medium text-muted-foreground">"Upcoming Deadlines"</p>
                        <Badge
                            variant=if sp.upcoming_deadlines.is_urgent { BadgeVariant::Destructive } else { BadgeVariant::Brand }
                            size=BadgeSize::Sm
                        >
                            {sp.upcoming_deadlines.urgency_label.clone()}
                        </Badge>
                    </div>
                    <div class="mt-3 grid grid-cols-3 gap-2 text-center">
                        {[
                            (sp.upcoming_deadlines.today_count, "Today"),
                            (sp.upcoming_deadlines.this_week_count, "This Week"),
                            (sp.upcoming_deadlines.this_month_count, "This Month"),
                        ].into_iter().map(|(cnt, lbl)| view! {
                            <div class="rounded bg-muted/50 py-1.5">
                                <p class="text-base font-semibold text-foreground">{cnt}</p>
                                <p class="text-[10px] text-muted-foreground">{lbl}</p>
                            </div>
                        }).collect_view()}
                    </div>
                </Card>
            </div>
        </div>
    }
}

#[component]
fn ModalCloseButton(on_close: Callback<()>) -> impl IntoView {
    view! {
        <Button
            variant=ButtonVariant::Ghost
            size=ButtonSize::IconSm
            class="text-muted-foreground"
            attr:r#type="button"
            attr:aria-label="Close"
            on:click=move |_| on_close.run(())
        >
            <Icon icon=i::LuX width="18" height="18" />
        </Button>
    }
}

#[component]
fn TablePagination(
    page: RwSignal<usize>,
    cur_page: usize,
    total_pages: usize,
    start: usize,
    end: usize,
    total: usize,
    noun: &'static str,
) -> impl IntoView {
    view! {
        <div class="mt-4 flex items-center justify-between text-xs text-muted-foreground">
            <span>{format!("Showing {} to {} of {} {noun}", if total == 0 { 0 } else { start + 1 }, end, total)}</span>
            <div class="flex items-center gap-2">
                <Button
                    variant=ButtonVariant::Outline size=ButtonSize::Sm class="h-7 px-2.5"
                    attr:r#type="button" attr:disabled=cur_page <= 1
                    on:click=move |_| page.update(|p| *p = (*p).saturating_sub(1).max(1))
                >"Previous"</Button>
                <span>{format!("Page {cur_page} of {total_pages}")}</span>
                <Button
                    variant=ButtonVariant::Outline size=ButtonSize::Sm class="h-7 px-2.5"
                    attr:r#type="button" attr:disabled=cur_page >= total_pages
                    on:click=move |_| page.update(|p| *p = (*p + 1).min(total_pages))
                >"Next"</Button>
            </div>
        </div>
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TicketSortCol {
    Name,
    Project,
    Status,
    Tag,
    Assignee,
    Due,
}

#[component]
fn TicketsBoard(
    title: &'static str,
    modal_title: &'static str,
    is_watched: bool,
    tickets: Vec<DashboardTicketDto>,
) -> impl IntoView {
    let navigate = use_navigate();
    let nav_cb = Callback::new(move |href: String| navigate(&href, Default::default()));
    let sort_col = RwSignal::new(TicketSortCol::Due);
    let sort_asc = RwSignal::new(true);
    let modal_open = RwSignal::new(false);
    let close_modal = Callback::new(move |()| modal_open.set(false));
    let page = RwSignal::new(1usize);
    let tickets_stored = StoredValue::new(tickets);

    let toggle_sort = move |col: TicketSortCol| {
        if sort_col.get_untracked() == col {
            sort_asc.update(|a| *a = !*a);
        } else {
            sort_col.set(col);
            sort_asc.set(true);
        }
    };

    let sorted = Memo::new(move |_| {
        let mut list = tickets_stored.get_value();
        let (col, asc) = (sort_col.get(), sort_asc.get());
        list.sort_by(|a, b| {
            let ord = match col {
                TicketSortCol::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                TicketSortCol::Project => a
                    .project_name
                    .to_lowercase()
                    .cmp(&b.project_name.to_lowercase()),
                TicketSortCol::Status => a.status.label().cmp(b.status.label()),
                TicketSortCol::Tag => a.tag_name.cmp(&b.tag_name),
                TicketSortCol::Assignee => a
                    .assignees
                    .first()
                    .map(|x| x.full_name.as_str())
                    .cmp(&b.assignees.first().map(|x| x.full_name.as_str())),
                TicketSortCol::Due => a.plan_end_at.cmp(&b.plan_end_at),
            };
            if asc { ord } else { ord.reverse() }
        });
        list
    });

    let count = tickets_stored.with_value(|t| t.len());

    let render_rows = move |rows: Vec<DashboardTicketDto>, clickable: bool| {
        rows.into_iter()
            .map(move |t| {
                let href = format!("/projects/{}/workflows/{}?ticket={}", t.project_id, t.workflow_id, t.ticket_id);
                let (dot_cls, txt_cls) = match t.status {
                    TicketStatus::Pending => ("bg-yellow-500", "text-yellow-600"),
                    TicketStatus::InProgress => ("bg-brand-600", "text-brand-600"),
                    TicketStatus::Finished => ("bg-green-500", "text-green-600"),
                };
                let (due_label, urgent) = if t.status == TicketStatus::Finished {
                    ("Done".to_string(), false)
                } else {
                    format_time_left(t.plan_end_at)
                };
                let tag_label = t.tag_name.clone().unwrap_or_else(|| "Untagged".to_string());
                let tag_style = match &t.tag_color {
                    Some(hex) => format!("background-color: {hex}1A; color: {hex};"),
                    None => "background-color: #eef2f6; color: #5b6472;".to_string(),
                };

                view! {
                    <TableRow
                        class=if clickable { "cursor-pointer" } else { "hover:bg-transparent" }
                        on:click=move |_| {
                            if clickable {
                                modal_open.set(false);
                                nav_cb.run(href.clone());
                            }
                        }
                    >
                        <TableCell class="font-medium text-foreground">{t.name}</TableCell>
                        <TableCell class="text-muted-foreground">{t.project_name}</TableCell>
                        <TableCell>
                            <span class=format!("inline-flex items-center gap-1.5 font-medium {txt_cls}")>
                                <span class=format!("h-2 w-2 rounded-full {dot_cls}")></span>
                                {t.status.label()}
                            </span>
                        </TableCell>
                        <TableCell class="text-xs">
                            <Badge variant=BadgeVariant::Muted class="font-medium" attr:style=tag_style>{tag_label}</Badge>
                        </TableCell>
                        {is_watched.then(|| {
                            let assignees = t.assignees.clone();
                            view! {
                                <TableCell>
                                    <div class="flex -space-x-1.5">
                                        {assignees.into_iter().take(3).map(|a| view! {
                                            <span
                                                title=a.full_name
                                                class="inline-flex h-6 w-6 items-center justify-center rounded-full text-[10px] font-semibold text-ink ring-2 ring-white"
                                                style=format!("background-color: {};", a.color)
                                            >{a.initials}</span>
                                        }).collect_view()}
                                    </div>
                                </TableCell>
                            }
                        })}
                        <TableCell class=if urgent { "text-right font-medium text-destructive" } else { "text-right font-medium text-muted-foreground" }>
                            {due_label}
                        </TableCell>
                    </TableRow>
                }
            })
            .collect_view()
    };

    view! {
        <Card class="overflow-hidden">
            <CardHeader>
                <div class="flex items-center gap-2.5">
                    <span class=if is_watched { "text-amber-600" } else { "text-brand-600" }>
                        {if is_watched {
                            view! { <Icon icon=i::LuEye width="18" height="18" /> }.into_any()
                        } else {
                            view! { <Icon icon=i::LuTicket width="18" height="18" /> }.into_any()
                        }}
                    </span>
                    <CardTitle>{title}</CardTitle>
                    <Badge variant=if is_watched { BadgeVariant::Warning } else { BadgeVariant::Brand }>{count}</Badge>
                </div>
                {(count > 0).then(|| view! {
                    <Button
                        variant=ButtonVariant::Link size=ButtonSize::Sm class="h-auto p-0 font-semibold"
                        attr:r#type="button"
                        on:click=move |_| { page.set(1); modal_open.set(true); }
                    >"View All"</Button>
                })}
            </CardHeader>

            <div class="overflow-x-auto">
                <Table>
                    <TableHeader>
                        <tr>
                            <TableHead class="cursor-pointer" on:click=move |_| toggle_sort(TicketSortCol::Name)>"Ticket Name"</TableHead>
                            <TableHead class="cursor-pointer" on:click=move |_| toggle_sort(TicketSortCol::Project)>"Project"</TableHead>
                            <TableHead class="cursor-pointer" on:click=move |_| toggle_sort(TicketSortCol::Status)>"Status"</TableHead>
                            <TableHead class="cursor-pointer" on:click=move |_| toggle_sort(TicketSortCol::Tag)>"Tags"</TableHead>
                            {is_watched.then(|| view! { <TableHead class="cursor-pointer" on:click=move |_| toggle_sort(TicketSortCol::Assignee)>"Assigned To"</TableHead> })}
                            <TableHead class="text-right cursor-pointer" on:click=move |_| toggle_sort(TicketSortCol::Due)>"Due Date"</TableHead>
                        </tr>
                    </TableHeader>
                    <TableBody>
                        {move || {
                            let list = sorted.get();
                            if list.is_empty() {
                                let cols = if is_watched { "6" } else { "5" };
                                view! {
                                    <TableRow class="hover:bg-transparent">
                                        <TableCell attr:colspan=cols class="py-8 text-center text-muted-foreground">"No tickets to show."</TableCell>
                                    </TableRow>
                                }.into_any()
                            } else {
                                render_rows(list.into_iter().take(5).collect(), true).into_any()
                            }
                        }}
                    </TableBody>
                </Table>
            </div>

            <Modal open=Signal::derive(move || modal_open.get()) on_close=close_modal max_width="max-w-5xl">
                <DialogHeader class="items-center">
                    <DialogTitle>{modal_title}</DialogTitle>
                    <ModalCloseButton on_close=close_modal />
                </DialogHeader>
                {move || {
                    let list = sorted.get();
                    let total = list.len();
                    let total_pages = total.div_ceil(10).max(1);
                    let cur_page = page.get().clamp(1, total_pages);
                    let start = (cur_page - 1) * 10;
                    let end = (start + 10).min(total);
                    let slice = list[start..end].to_vec();

                    view! {
                        <div class="overflow-x-auto max-h-[60vh] overflow-y-auto border border-border rounded-md">
                            <Table>
                                <TableHeader class="sticky top-0 bg-muted">
                                    <tr>
                                        <TableHead>"Ticket Name"</TableHead>
                                        <TableHead>"Project"</TableHead>
                                        <TableHead>"Status"</TableHead>
                                        <TableHead>"Tags"</TableHead>
                                        {is_watched.then(|| view! { <TableHead>"Assigned To"</TableHead> })}
                                        <TableHead class="text-right">"Due Date"</TableHead>
                                    </tr>
                                </TableHeader>
                                <TableBody>{render_rows(slice, true)}</TableBody>
                            </Table>
                        </div>
                        <TablePagination page=page cur_page=cur_page total_pages=total_pages start=start end=end total=total noun="tickets" />
                    }
                }}
            </Modal>
        </Card>
    }
}

#[component]
fn PendingContracts(contracts: Vec<PendingContractDto>) -> impl IntoView {
    let navigate = use_navigate();
    let nav_cb = Callback::new(move |href: String| navigate(&href, Default::default()));
    let modal_open = RwSignal::new(false);
    let close_modal = Callback::new(move |()| modal_open.set(false));
    let page = RwSignal::new(1usize);
    let pending_count = contracts.iter().filter(|c| !c.is_executed).count();
    let total_count = contracts.len();
    let stored = StoredValue::new(contracts);

    let contract_headers = || {
        view! {
            <tr>
                <TableHead>"DOCUMENT"</TableHead>
                <TableHead>"PROJECT"</TableHead>
                <TableHead>"STATUS"</TableHead>
                <TableHead class="text-right">"ACTION"</TableHead>
            </tr>
        }
    };

    let render_rows = move |rows: Vec<PendingContractDto>| {
        rows.into_iter()
            .map(move |c| {
                let href = format!("/projects/{}/contract", c.project_id);
                let (dot, txt, label) = if c.is_executed {
                    ("bg-emerald-500", "text-emerald-700", "Executed")
                } else {
                    ("bg-amber-500", "text-amber-800", "Pending Signature")
                };
                view! {
                    <TableRow class="hover:bg-transparent">
                        <TableCell class="font-medium text-foreground">{c.document_name}</TableCell>
                        <TableCell class="text-muted-foreground">{c.project_name}</TableCell>
                        <TableCell>
                            <span class=format!("inline-flex items-center gap-1.5 font-medium {txt}")>
                                <span class=format!("h-2 w-2 rounded-full {dot}")></span>
                                {label}
                            </span>
                        </TableCell>
                        <TableCell class="text-right">
                            <Button size=ButtonSize::Sm attr:r#type="button" on:click=move |_| nav_cb.run(href.clone())>
                                "Review and Sign"
                            </Button>
                        </TableCell>
                    </TableRow>
                }
            })
            .collect_view()
    };

    view! {
        <Card class="overflow-hidden">
            <CardHeader>
                <div class="flex items-center gap-2.5">
                    <span class="text-brand-600"><Icon icon=i::LuScrollText width="18" height="18" /></span>
                    <CardTitle>"Contracts"</CardTitle>
                    <Badge variant=BadgeVariant::Warning size=BadgeSize::Sm class="text-[11px]">
                        {format!("{pending_count} PENDING")}
                    </Badge>
                </div>
                {(total_count > 0).then(|| view! {
                    <Button
                        variant=ButtonVariant::Link size=ButtonSize::Sm class="h-auto p-0 font-semibold"
                        attr:r#type="button"
                        on:click=move |_| { page.set(1); modal_open.set(true); }
                    >"View All"</Button>
                })}
            </CardHeader>

            <div class="overflow-x-auto">
                <Table>
                    <TableHeader>{contract_headers()}</TableHeader>
                    <TableBody>
                        {move || {
                            let list = stored.get_value();
                            if list.is_empty() {
                                view! {
                                    <TableRow class="hover:bg-transparent">
                                        <TableCell attr:colspan="4" class="py-8 text-center text-muted-foreground">"No contracts to show."</TableCell>
                                    </TableRow>
                                }.into_any()
                            } else {
                                render_rows(list.into_iter().take(5).collect()).into_any()
                            }
                        }}
                    </TableBody>
                </Table>
            </div>

            <Modal open=Signal::derive(move || modal_open.get()) on_close=close_modal max_width="max-w-4xl">
                <DialogHeader class="items-center">
                    <div class="flex items-center gap-2">
                        <DialogTitle>"Pending Contracts"</DialogTitle>
                        <Badge variant=BadgeVariant::Brand size=BadgeSize::Sm class="text-[11px]">
                            {format!("{total_count} TOTAL")}
                        </Badge>
                    </div>
                    <ModalCloseButton on_close=close_modal />
                </DialogHeader>
                {move || {
                    let list = stored.get_value();
                    let total = list.len();
                    let total_pages = total.div_ceil(10).max(1);
                    let cur_page = page.get().clamp(1, total_pages);
                    let start = (cur_page - 1) * 10;
                    let end = (start + 10).min(total);
                    let slice = list[start..end].to_vec();
                    view! {
                        <div class="overflow-x-auto border border-border rounded-md">
                            <Table>
                                <TableHeader class="bg-muted">{contract_headers()}</TableHeader>
                                <TableBody>{render_rows(slice)}</TableBody>
                            </Table>
                        </div>
                        <TablePagination page=page cur_page=cur_page total_pages=total_pages start=start end=end total=total noun="contracts" />
                    }
                }}
            </Modal>
        </Card>
    }
}
