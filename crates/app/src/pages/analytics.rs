use crate::api::get_project_gantt_fn;
use crate::shell::{AppShell, BreadcrumbItem, use_breadcrumbs};
use crate::ui::{
    Alert, AlertVariant, BackLink, Button, ButtonSize, ButtonVariant, Card, CardDescription,
    CardTitle, Empty, EmptyDescription, EmptyTitle, PageSubtitle, PageTitle,
};
use chrono::{Datelike, Duration, NaiveDate, Utc};
use domain::{GanttLevel, GanttRowDto, GanttTab, derive_gantt_row_status, gantt_status_color};
use icondata as i;
use leptos::prelude::*;
use leptos_icons::Icon;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

#[component]
pub fn DashboardAnalyticsPage() -> impl IntoView {
    let bc = use_breadcrumbs();
    let params = use_params_map();

    let project_id = Memo::new(move |_| {
        params
            .get()
            .get("projectId")
            .and_then(|s| Uuid::parse_str(&s).ok())
    });

    let reload = RwSignal::new(0u32);
    let gantt_res = Resource::new(
        move || (project_id.get(), reload.get()),
        |(pid, _)| async move {
            match pid {
                Some(id) => get_project_gantt_fn(id).await,
                None => Err(ServerFnError::new("Invalid project ID")),
            }
        },
    );

    Effect::new(move |_| {
        if let Some(Ok(data)) = gantt_res.get() {
            bc.set(vec![
                BreadcrumbItem {
                    label: "Projects".into(),
                    href: Some("/projects".into()),
                },
                BreadcrumbItem {
                    label: data.project_name.clone(),
                    href: Some(format!("/projects/{}", data.project_id)),
                },
                BreadcrumbItem {
                    label: "Dashboard Analytics".into(),
                    href: None,
                },
            ]);
        }
    });

    let tab = RwSignal::new(GanttTab::Actual);
    let level = RwSignal::new(GanttLevel::Phases);
    let today = Utc::now();

    let loading_msg = move || {
        view! {
            <div class="py-12 text-center text-sm text-muted-foreground">
                {format!("Loading {} timeline…", level.get().header_label().to_lowercase())}
            </div>
        }
    };

    view! {
        <AppShell>
            {move || {
                let back = project_id.get().map(|id| format!("/projects/{id}")).unwrap_or_else(|| "/projects".into());
                view! { <BackLink href=back /> }
            }}

            <div class="space-y-6">
                <div>
                    <PageTitle>"Dashboard Analytics"</PageTitle>
                    <PageSubtitle>"Track project timelines and progress across phases, modules, and workflows."</PageSubtitle>
                </div>

                // Planned Gantt / Actual Gantt Tabs
                <div class="flex items-center gap-6 border-b border-border">
                    {[(GanttTab::Planned, "Planned Gantt"), (GanttTab::Actual, "Actual Gantt")].into_iter().map(|(t, lbl)| {
                        let active = move || tab.get() == t;
                        view! {
                            <button
                                type="button"
                                class=move || format!(
                                    "pb-3 text-sm font-medium border-b-2 -mb-px transition-colors cursor-pointer {}",
                                    if active() { "border-primary text-primary" } else { "border-transparent text-muted-foreground hover:text-foreground" }
                                )
                                on:click=move |_| tab.set(t)
                            >{lbl}</button>
                        }
                    }).collect_view()}
                </div>

                // Card container with TAB_COPY + LevelFilterPills + Read-Only Gantt
                <Card class="p-6 space-y-5">
                    <div class="flex flex-wrap items-start justify-between gap-4">
                        <div class="max-w-3xl">
                            <CardTitle class="text-lg">
                                {move || match tab.get() {
                                    GanttTab::Planned => "Planned Gantt Chart",
                                    GanttTab::Actual => "Actual Gantt Chart",
                                }}
                            </CardTitle>
                            <CardDescription class="mt-1 leading-relaxed">
                                {move || match tab.get() {
                                    GanttTab::Planned => "The Planned Gantt chart displays the scheduled timeline of a project, showing when each task is intended to start and finish before work begins. It helps teams visualize task durations and deadlines, making it easier to plan resources and track progress against the original schedule.",
                                    GanttTab::Actual => "The actual Gantt chart shows the real progress of a project by displaying when tasks actually started, finished, or are currently in progress. It provides an accurate timeline of completed and ongoing work, allowing teams to monitor the current status of the project.",
                                }}
                            </CardDescription>
                        </div>

                        <div class="inline-flex items-center gap-1.5 rounded-lg bg-muted/60 p-1">
                            {[
                                (GanttLevel::Phases, "Phases", i::LuLayers),
                                (GanttLevel::Modules, "Modules", i::LuLayoutGrid),
                                (GanttLevel::Workflows, "Workflows", i::LuWorkflow),
                            ].into_iter().map(|(lv, lbl, ic)| {
                                let active = move || level.get() == lv;
                                view! {
                                    <Button
                                        variant=ButtonVariant::Ghost size=ButtonSize::Sm
                                        attr:r#type="button" attr:aria-pressed=move || active().to_string()
                                        class=Signal::derive(move || if active() {
                                            "h-7 bg-neutral-surface text-primary shadow-xs hover:bg-neutral-surface".to_string()
                                        } else {
                                            "h-7 text-muted-foreground hover:text-foreground hover:bg-transparent".to_string()
                                        })
                                        on:click=move |_| level.set(lv)
                                    >
                                        <Icon icon=ic width="14" height="14" />
                                        <span>{lbl}</span>
                                    </Button>
                                }
                            }).collect_view()}
                        </div>
                    </div>

                    <Suspense fallback=loading_msg>
                        {move || match gantt_res.get() {
                            None => loading_msg().into_any(),
                            Some(Err(_)) => view! {
                                <Alert variant=AlertVariant::Destructive class="items-center justify-between">
                                    <span>{format!("Failed to load {} for this project.", level.get().header_label().to_lowercase())}</span>
                                    <Button variant=ButtonVariant::DestructiveOutline size=ButtonSize::Sm attr:r#type="button" on:click=move |_| reload.update(|n| *n += 1)>
                                        "Retry"
                                    </Button>
                                </Alert>
                            }.into_any(),
                            Some(Ok(data)) => {
                                let (cur_level, cur_tab) = (level.get(), tab.get());
                                let rows: Vec<GanttRowDto> = match cur_level {
                                    GanttLevel::Phases => data.phases.clone(),
                                    GanttLevel::Modules => data.modules.clone(),
                                    GanttLevel::Workflows => data.workflows.clone(),
                                };
                                if rows.is_empty() {
                                    view! {
                                        <Empty class="py-16 border-0 bg-transparent">
                                            <span class="text-muted-foreground"><Icon icon=i::LuBan width="40" height="40" /></span>
                                            <EmptyTitle class="mt-1 text-base font-medium">"Nothing to show yet"</EmptyTitle>
                                            <EmptyDescription>
                                                {format!("Add {} to this project to see its timeline here.", cur_level.header_label())}
                                            </EmptyDescription>
                                        </Empty>
                                    }.into_any()
                                } else {
                                    view! { <ReadOnlyGanttChart rows=rows level=cur_level tab=cur_tab today=today /> }.into_any()
                                }
                            }
                        }}
                    </Suspense>
                </Card>
            </div>
        </AppShell>
    }
}

/// Clean, purpose-built, read-only Leptos Gantt chart replacing the 2,500-line vendored `reui/gantt`.
#[component]
fn ReadOnlyGanttChart(
    rows: Vec<GanttRowDto>,
    level: GanttLevel,
    tab: GanttTab,
    today: chrono::DateTime<Utc>,
) -> impl IntoView {
    let today_date = today.date_naive();
    let mut min_date = today_date - Duration::days(30);
    let mut max_date = today_date + Duration::days(60);

    for r in &rows {
        min_date = min_date.min(r.plan_start_at.date_naive());
        max_date = max_date.max(r.plan_end_at.date_naive());
        if let Some(a) = r.actual_start_at {
            min_date = min_date.min(a.date_naive());
        }
        if let Some(e) = r.actual_end_at {
            max_date = max_date.max(e.date_naive());
        }
    }

    let start_date =
        NaiveDate::from_ymd_opt(min_date.year(), min_date.month(), 1).unwrap_or(min_date);
    let total_days = ((max_date + Duration::days(14)) - start_date)
        .num_days()
        .max(90) as usize;
    let total_weeks = total_days.div_ceil(7);
    let week_px: usize = 80;
    let timeline_px = total_weeks * week_px;
    let span_end = start_date + Duration::days((total_weeks * 7) as i64);

    let mut months: Vec<(String, usize)> = Vec::new();
    let mut cursor = start_date;
    let mut used_px: usize = 0;
    while cursor < span_end {
        let next_month = if cursor.month() == 12 {
            NaiveDate::from_ymd_opt(cursor.year() + 1, 1, 1).unwrap()
        } else {
            NaiveDate::from_ymd_opt(cursor.year(), cursor.month() + 1, 1).unwrap()
        };
        let end_band = span_end.min(next_month);
        let px = if end_band >= span_end {
            timeline_px.saturating_sub(used_px)
        } else {
            let days_in_band = (end_band - cursor).num_days().max(1) as usize;
            ((days_in_band * week_px) as f64 / 7.0).round() as usize
        };
        used_px += px;
        months.push((cursor.format("%B %Y").to_string().to_uppercase(), px));
        cursor = next_month;
    }

    let weeks: Vec<String> = (0..total_weeks)
        .map(|w| {
            format!(
                "W{}",
                (start_date + Duration::days((w * 7) as i64))
                    .iso_week()
                    .week()
            )
        })
        .collect();

    let total_span_secs = ((total_weeks * 7) as f64) * 86_400.0;
    let start_ts = start_date
        .and_hms_opt(0, 0, 0)
        .unwrap()
        .and_utc()
        .timestamp() as f64;
    let today_pct =
        (((today.timestamp() as f64) - start_ts) / total_span_secs * 100.0).clamp(0.0, 100.0);

    view! {
        <div class="h-128 overflow-auto rounded-md border border-input bg-neutral-surface scroll-smooth">
            <div class="flex min-w-max">
                // Fixed 220px left tree column
                <div class="sticky left-0 z-30 w-[220px] shrink-0 border-r border-input bg-neutral-surface">
                    <div class="sticky top-0 z-30 h-16 border-b border-input bg-neutral-surface flex flex-col justify-end px-4 pb-2">
                        <div class="absolute inset-x-0 top-8 h-px bg-input"></div>
                        <span class="text-xs font-semibold text-foreground">{level.header_label()}</span>
                    </div>
                    {rows.iter().map(|row| {
                        let color = gantt_status_color(derive_gantt_row_status(row.actual_start_at, row.actual_end_at));
                        view! {
                            <div class="h-20 border-b border-input px-4 flex flex-col justify-center">
                                {row.number.map(|n| view! {
                                    <span class="font-mono text-[11px] font-semibold uppercase tracking-wide" style=format!("color: {color};")>
                                        {format!("{} {:02}", level.singular_upper(), n)}
                                    </span>
                                })}
                                <span class="text-sm font-medium text-foreground truncate" title=row.name.clone()>{row.name.clone()}</span>
                            </div>
                        }
                    }).collect_view()}
                </div>

                // Timeline pane
                <div class="relative flex-1" style=format!("width: {timeline_px}px;")>
                    <div class="sticky top-0 z-20 h-16 border-b border-input bg-neutral-surface">
                        <div class="flex h-8 border-b border-input">
                            {months.into_iter().map(|(label, px)| view! {
                                <div class="flex items-center justify-center border-r border-input font-mono text-[11px] font-medium tracking-[0.08em] text-muted-foreground shrink-0" style=format!("width: {px}px;")>
                                    {label}
                                </div>
                            }).collect_view()}
                        </div>
                        <div class="flex h-8">
                            {weeks.into_iter().map(|wk| view! {
                                <div class="flex items-center justify-center border-r border-input font-mono text-[10px] text-muted-foreground shrink-0" style=format!("width: {week_px}px;")>
                                    {wk}
                                </div>
                            }).collect_view()}
                        </div>
                    </div>

                    <div class="relative">
                        <div class="pointer-events-none absolute inset-0 flex">
                            {(0..total_weeks).map(|_| view! {
                                <div class="h-full border-r border-input shrink-0" style=format!("width: {week_px}px;")></div>
                            }).collect_view()}
                        </div>

                        <div class="pointer-events-none absolute top-0 bottom-0 z-10 w-[2px] gantt-today-line" style=format!("left: {today_pct:.3}%;")>
                            <span class="absolute top-1 -translate-x-1/2 rounded bg-destructive px-1.5 py-0.5 font-mono text-[9px] font-semibold tracking-wider text-destructive-foreground whitespace-nowrap shadow-xs">
                                "TODAY"
                            </span>
                        </div>

                        {rows.into_iter().map(|row| {
                            let color = gantt_status_color(derive_gantt_row_status(row.actual_start_at, row.actual_end_at));
                            let range = match tab {
                                GanttTab::Planned => Some((row.plan_start_at, row.plan_end_at)),
                                GanttTab::Actual => row.actual_start_at.and_then(|s| {
                                    let e = row.actual_end_at.unwrap_or(today);
                                    (e > s).then_some((s, e))
                                }),
                            };
                            view! {
                                <div class="relative h-20 border-b border-input flex items-center">
                                    {range.map(|(s, e)| {
                                        let left_pct = (((s.timestamp() as f64) - start_ts) / total_span_secs * 100.0).clamp(0.0, 100.0);
                                        let right_pct = (((e.timestamp() as f64) - start_ts) / total_span_secs * 100.0).clamp(left_pct, 100.0);
                                        let width_pct = (right_pct - left_pct).max(0.8);
                                        let bar_style = match tab {
                                            GanttTab::Planned => format!("left: {left_pct:.3}%; width: {width_pct:.3}%; border: 2px dashed {color}; color: {color}; background-color: transparent;"),
                                            GanttTab::Actual => format!("left: {left_pct:.3}%; width: {width_pct:.3}%; background-color: {color}; color: #FFFFFF;"),
                                        };
                                        let tip = format!(
                                            "{}: {} — {}",
                                            row.name,
                                            s.format("%b %d, %Y"),
                                            e.format("%b %d, %Y")
                                        );
                                        view! {
                                            <div class="absolute h-9 rounded-sm px-2.5 flex items-center text-xs font-medium truncate shadow-xs" style=bar_style title=tip>
                                                <span class="truncate">{row.name}</span>
                                            </div>
                                        }
                                    })}
                                </div>
                            }
                        }).collect_view()}
                    </div>
                </div>
            </div>
        </div>
    }
}
