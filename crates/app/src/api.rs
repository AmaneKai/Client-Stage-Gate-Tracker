use domain::*;
use leptos::prelude::*;
use uuid::Uuid;

#[cfg(feature = "ssr")]
fn map_err(e: AppError) -> ServerFnError {
    ServerFnError::new(e.message().to_string())
}

#[cfg(feature = "ssr")]
fn require_ctx() -> Result<(server::AppState, Uuid), ServerFnError> {
    let state = use_context::<server::AppState>()
        .ok_or_else(|| ServerFnError::new("Server state unavailable."))?;
    let session = use_context::<Option<server::SessionUser>>().flatten();
    let user_id = server::authz::assert_authenticated(session.as_ref()).map_err(map_err)?;
    Ok((state, user_id))
}

#[cfg(feature = "ssr")]
fn append_set_cookie(cookie: axum_extra::extract::cookie::Cookie<'static>) {
    if let Some(resp) = use_context::<leptos_axum::ResponseOptions>()
        && let Ok(val) = http::HeaderValue::from_str(&cookie.to_string())
    {
        resp.append_header(http::header::SET_COOKIE, val);
    }
}

// ── Auth & Profile ────────────────────────────────────────────────────────────

#[server]
pub async fn get_current_profile_fn() -> Result<Option<ProfileDto>, ServerFnError> {
    let state = use_context::<server::AppState>()
        .ok_or_else(|| ServerFnError::new("Server state unavailable."))?;
    let Some(session) = use_context::<Option<server::SessionUser>>().flatten() else {
        return Ok(None);
    };
    match server::repo::auth_profile::get_profile_dto(&state.db, session.user_id).await {
        Ok(p) => Ok(Some(p)),
        Err(_) => Ok(None),
    }
}

#[server]
pub async fn login_fn(input: LoginInput) -> Result<ProfileDto, ServerFnError> {
    use garde::Validate;
    input
        .validate()
        .map_err(|e| ServerFnError::new(first_validation_error(&e)))?;

    let state = use_context::<server::AppState>()
        .ok_or_else(|| ServerFnError::new("Server state unavailable."))?;
    let sess = state
        .supabase
        .sign_in_with_password(input.email.trim(), &input.password)
        .await
        .map_err(map_err)?;

    let (access, refresh) = server::http::build_session_cookies(
        sess.access_token,
        sess.refresh_token,
        state.config.is_production,
    );
    append_set_cookie(access);
    append_set_cookie(refresh);

    server::repo::auth_profile::get_profile_dto(&state.db, sess.user.id)
        .await
        .map_err(map_err)
}

#[server]
pub async fn logout_fn() -> Result<(), ServerFnError> {
    let state = use_context::<server::AppState>()
        .ok_or_else(|| ServerFnError::new("Server state unavailable."))?;
    if let Some(session) = use_context::<Option<server::SessionUser>>().flatten() {
        let _ = state.supabase.sign_out(&session.access_token).await;
    }
    let (access, refresh) = server::http::build_clear_cookies(state.config.is_production);
    append_set_cookie(access);
    append_set_cookie(refresh);
    Ok(())
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SignupOutcome {
    pub has_session: bool,
    pub message: String,
}

#[server]
pub async fn signup_staff_fn(input: StaffSignupInput) -> Result<SignupOutcome, ServerFnError> {
    use garde::Validate;
    input
        .validate()
        .map_err(|e| ServerFnError::new(first_validation_error(&e)))?;

    let state = use_context::<server::AppState>()
        .ok_or_else(|| ServerFnError::new("Server state unavailable."))?;

    if server::repo::auth_profile::email_exists(&state.db, &input.email)
        .await
        .map_err(map_err)?
    {
        return Err(ServerFnError::new(
            "An account with this email already exists.",
        ));
    }

    // Verify department invite code BEFORE creating the Supabase Auth user
    server::repo::auth_profile::resolve_department_by_invite_code(
        &state.db,
        &state.config.client_invite_pepper,
        &input.invite_code,
    )
    .await
    .map_err(map_err)?;

    let (code_verifier, code_challenge) = server::crypto::generate_pkce_pair();
    let redirect_to = format!("{}/signup-callback", state.config.site_url);
    let signup_resp = state
        .supabase
        .sign_up(
            input.email.trim(),
            &input.password,
            serde_json::json!({
                "first_name": input.first_name.trim(),
                "last_name": input.last_name.trim(),
                "job_title": input.job_title.trim(),
                "phone": input.phone.trim(),
            }),
            &redirect_to,
            &code_challenge,
        )
        .await
        .map_err(map_err)?;

    let user_id = signup_resp
        .user_id()
        .ok_or_else(|| ServerFnError::new("Could not determine created user ID."))?;

    let has_session = signup_resp.access_token.is_some() && signup_resp.refresh_token.is_some();

    server::repo::auth_profile::create_profile_for_signup(
        &state.db,
        &state.config.client_invite_pepper,
        server::repo::auth_profile::CreateProfileParams {
            user_id,
            is_authenticated_session: has_session,
            first_name: input.first_name,
            last_name: input.last_name,
            email: input.email,
            phone: input.phone,
            job_title: Some(input.job_title),
            client_invite_code: None,
            department_invite_code: Some(input.invite_code),
        },
    )
    .await
    .map_err(map_err)?;

    if let (Some(at), Some(rt)) = (signup_resp.access_token, signup_resp.refresh_token) {
        let (access, refresh) =
            server::http::build_session_cookies(at, rt, state.config.is_production);
        append_set_cookie(access);
        append_set_cookie(refresh);
    } else {
        append_set_cookie(server::http::build_pkce_verifier_cookie(
            code_verifier,
            state.config.is_production,
        ));
    }

    Ok(SignupOutcome {
        has_session,
        message: "Account created! Check your email to confirm your account before logging in."
            .to_string(),
    })
}

#[server]
pub async fn signup_client_fn(input: ClientSignupInput) -> Result<SignupOutcome, ServerFnError> {
    use garde::Validate;
    input
        .validate()
        .map_err(|e| ServerFnError::new(first_validation_error(&e)))?;

    let state = use_context::<server::AppState>()
        .ok_or_else(|| ServerFnError::new("Server state unavailable."))?;

    if server::repo::auth_profile::email_exists(&state.db, &input.email)
        .await
        .map_err(map_err)?
    {
        return Err(ServerFnError::new(
            "An account with this email already exists.",
        ));
    }

    let (client_id, _) = server::repo::clients::resolve_client_by_invite_code(
        &state.db,
        &state.config.client_invite_pepper,
        &input.invite_code,
    )
    .await
    .map_err(map_err)?;

    let (code_verifier, code_challenge) = server::crypto::generate_pkce_pair();
    let redirect_to = format!("{}/signup-callback", state.config.site_url);
    let signup_resp = state
        .supabase
        .sign_up(
            input.email.trim(),
            &input.password,
            serde_json::json!({
                "first_name": input.first_name.trim(),
                "last_name": input.last_name.trim(),
                "client_id": client_id,
                "phone": input.phone.trim(),
            }),
            &redirect_to,
            &code_challenge,
        )
        .await
        .map_err(map_err)?;

    let user_id = signup_resp
        .user_id()
        .ok_or_else(|| ServerFnError::new("Could not determine created user ID."))?;

    let has_session = signup_resp.access_token.is_some() && signup_resp.refresh_token.is_some();

    server::repo::auth_profile::create_profile_for_signup(
        &state.db,
        &state.config.client_invite_pepper,
        server::repo::auth_profile::CreateProfileParams {
            user_id,
            is_authenticated_session: has_session,
            first_name: input.first_name,
            last_name: input.last_name,
            email: input.email,
            phone: input.phone,
            job_title: None,
            client_invite_code: Some(input.invite_code),
            department_invite_code: None,
        },
    )
    .await
    .map_err(map_err)?;

    if let (Some(at), Some(rt)) = (signup_resp.access_token, signup_resp.refresh_token) {
        let (access, refresh) =
            server::http::build_session_cookies(at, rt, state.config.is_production);
        append_set_cookie(access);
        append_set_cookie(refresh);
    } else {
        append_set_cookie(server::http::build_pkce_verifier_cookie(
            code_verifier,
            state.config.is_production,
        ));
    }

    Ok(SignupOutcome {
        has_session,
        message: "Account created! Check your email to confirm your account before logging in."
            .to_string(),
    })
}

#[server]
pub async fn get_dashboard_role_fn() -> Result<DashboardRole, ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::auth_profile::get_dashboard_role(&state.db, user_id)
        .await
        .map_err(map_err)
}

// ── Dashboard ─────────────────────────────────────────────────────────────────

#[server]
pub async fn get_dashboard_data_fn() -> Result<DashboardDataDto, ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::dashboard::get_dashboard_data(&state.db, user_id)
        .await
        .map_err(map_err)
}

// ── Clients & Team ────────────────────────────────────────────────────────────

#[server]
pub async fn list_clients_fn() -> Result<Vec<ClientSummaryDto>, ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::clients::list_clients(&state.db, user_id)
        .await
        .map_err(map_err)
}

#[server]
pub async fn create_client_fn(
    input: ClientCreateInput,
) -> Result<ClientInviteResultDto, ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::clients::create_client(
        &state.db,
        &state.config.client_invite_pepper,
        user_id,
        input,
    )
    .await
    .map_err(map_err)
}

#[server]
pub async fn update_client_fn(input: ClientUpdateInput) -> Result<ClientSummaryDto, ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::clients::update_client(&state.db, user_id, input)
        .await
        .map_err(map_err)
}

#[server]
pub async fn regenerate_client_code_fn(
    client_id: Uuid,
) -> Result<ClientInviteResultDto, ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::clients::regenerate_client_invite_code(
        &state.db,
        &state.config.client_invite_pepper,
        user_id,
        client_id,
    )
    .await
    .map_err(map_err)
}

#[server]
pub async fn list_team_profiles_fn() -> Result<Vec<TeamMemberDto>, ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::auth_profile::list_team_profiles(&state.db, user_id)
        .await
        .map_err(map_err)
}

#[server]
pub async fn generate_staff_invite_code_fn(
    department_name: String,
) -> Result<StaffInviteResultDto, ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::auth_profile::generate_staff_invite_code(
        &state.db,
        &state.config.client_invite_pepper,
        user_id,
        &department_name,
    )
    .await
    .map_err(map_err)
}

// ── Projects & Members ────────────────────────────────────────────────────────

#[server]
pub async fn list_projects_fn() -> Result<Vec<ProjectCardDto>, ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::projects::list_projects_for_member(&state.db, user_id)
        .await
        .map_err(map_err)
}

#[server]
pub async fn get_project_name_fn(project_id: Uuid) -> Result<String, ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::projects::get_project_name(&state.db, user_id, project_id)
        .await
        .map_err(map_err)
}

#[server]
pub async fn get_project_structure_fn(
    project_id: Uuid,
) -> Result<ProjectStructureDto, ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::projects::get_project_structure(&state.db, user_id, project_id)
        .await
        .map_err(map_err)
}

#[server]
pub async fn create_project_fn(input: ProjectCreateInput) -> Result<ProjectCardDto, ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::projects::create_project(&state.db, user_id, input)
        .await
        .map_err(map_err)
}

#[server]
pub async fn update_project_fn(input: ProjectUpdateInput) -> Result<(), ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::projects::update_project(&state.db, user_id, input)
        .await
        .map_err(map_err)
}

#[server]
pub async fn delete_project_fn(
    project_id: Uuid,
    confirmation_name: String,
) -> Result<(), ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::projects::soft_delete_project(&state.db, user_id, project_id, &confirmation_name)
        .await
        .map_err(map_err)
}

#[server]
pub async fn list_project_members_fn(
    project_id: Uuid,
) -> Result<Vec<ProjectMemberDto>, ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::projects::list_project_members(&state.db, user_id, project_id)
        .await
        .map_err(map_err)
}

#[server]
pub async fn search_staff_profiles_fn(query: String) -> Result<Vec<TeamMemberDto>, ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::projects::search_staff_profiles(&state.db, user_id, &query)
        .await
        .map_err(map_err)
}

#[server]
pub async fn add_project_member_fn(
    project_id: Uuid,
    profile_id: Uuid,
    role_name: String,
) -> Result<(), ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::projects::add_project_member(
        &state.db, user_id, project_id, profile_id, &role_name,
    )
    .await
    .map_err(map_err)
}

#[server]
pub async fn remove_project_member_fn(
    project_id: Uuid,
    profile_id: Uuid,
) -> Result<(), ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::projects::remove_project_member(&state.db, user_id, project_id, profile_id)
        .await
        .map_err(map_err)
}

// ── Stages, Phases, Modules, Workflows, Gantt ─────────────────────────────────

#[server]
pub async fn create_stage_fn(input: StageCreateInput) -> Result<Uuid, ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::stages::create_stage(&state.db, user_id, input)
        .await
        .map_err(map_err)
}

#[server]
pub async fn update_stage_fn(input: StageUpdateInput) -> Result<(), ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::stages::update_stage(&state.db, user_id, input)
        .await
        .map_err(map_err)
}

#[server]
pub async fn delete_stage_fn(stage_id: Uuid) -> Result<(), ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::stages::cascade_soft_delete_stage(&state.db, user_id, stage_id)
        .await
        .map_err(map_err)
}

#[server]
pub async fn get_stage_tree_fn(stage_id: Uuid) -> Result<StageTreeDto, ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::stages::get_stage_tree(&state.db, user_id, stage_id)
        .await
        .map_err(map_err)
}

#[server]
pub async fn create_phase_fn(input: PhaseCreateInput) -> Result<Uuid, ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::stages::create_phase(&state.db, user_id, input)
        .await
        .map_err(map_err)
}

#[server]
pub async fn update_phase_fn(input: PhaseUpdateInput) -> Result<(), ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::stages::update_phase(&state.db, user_id, input)
        .await
        .map_err(map_err)
}

#[server]
pub async fn reorder_phase_fn(phase_id: Uuid, target_number: usize) -> Result<(), ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::stages::reorder_phase(&state.db, user_id, phase_id, target_number)
        .await
        .map_err(map_err)
}

#[server]
pub async fn delete_phase_fn(phase_id: Uuid) -> Result<(), ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::stages::cascade_soft_delete_phase(&state.db, user_id, phase_id)
        .await
        .map_err(map_err)
}

#[server]
pub async fn create_module_fn(input: ModuleCreateInput) -> Result<Uuid, ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::stages::create_module(&state.db, user_id, input)
        .await
        .map_err(map_err)
}

#[server]
pub async fn update_module_fn(input: ModuleUpdateInput) -> Result<(), ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::stages::update_module(&state.db, user_id, input)
        .await
        .map_err(map_err)
}

#[server]
pub async fn delete_module_fn(module_id: Uuid) -> Result<(), ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::stages::cascade_soft_delete_module(&state.db, user_id, module_id)
        .await
        .map_err(map_err)
}

#[server]
pub async fn create_workflow_fn(input: WorkflowCreateInput) -> Result<Uuid, ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::stages::create_workflow(&state.db, user_id, input)
        .await
        .map_err(map_err)
}

#[server]
pub async fn update_workflow_fn(input: WorkflowUpdateInput) -> Result<(), ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::stages::update_workflow(&state.db, user_id, input)
        .await
        .map_err(map_err)
}

#[server]
pub async fn reorder_workflow_fn(
    workflow_id: Uuid,
    target_number: usize,
) -> Result<(), ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::stages::reorder_workflow(&state.db, user_id, workflow_id, target_number)
        .await
        .map_err(map_err)
}

#[server]
pub async fn delete_workflow_fn(workflow_id: Uuid) -> Result<(), ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::stages::cascade_soft_delete_workflow(&state.db, user_id, workflow_id)
        .await
        .map_err(map_err)
}

#[server]
pub async fn get_workflow_context_fn(
    workflow_id: Uuid,
) -> Result<WorkflowContextDto, ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::stages::get_workflow_context(&state.db, user_id, workflow_id)
        .await
        .map_err(map_err)
}

#[server]
pub async fn get_project_gantt_fn(project_id: Uuid) -> Result<ProjectGanttDto, ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::stages::get_project_gantt(&state.db, user_id, project_id)
        .await
        .map_err(map_err)
}

// ── Tickets, Comments & Tags ──────────────────────────────────────────────────

#[server]
pub async fn create_ticket_fn(input: TicketCreateInput) -> Result<Uuid, ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::tickets::create_ticket(&state.db, &state.config.supabase_url, user_id, input)
        .await
        .map_err(map_err)
}

#[server]
pub async fn update_ticket_fn(input: TicketUpdateInput) -> Result<(), ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::tickets::update_ticket(&state.db, user_id, input)
        .await
        .map_err(map_err)
}

#[server]
pub async fn update_ticket_status_fn(
    ticket_id: Uuid,
    status: TicketStatus,
) -> Result<(), ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::tickets::update_ticket_status(&state.db, user_id, ticket_id, status)
        .await
        .map_err(map_err)
}

#[server]
pub async fn delete_ticket_fn(
    ticket_id: Uuid,
    mode: DeleteTicketMode,
) -> Result<(), ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::tickets::delete_ticket(&state.db, user_id, ticket_id, mode)
        .await
        .map_err(map_err)
}

#[server]
pub async fn update_ticket_parent_fn(
    ticket_id: Uuid,
    parent_id: Option<Uuid>,
) -> Result<(), ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::tickets::update_ticket_parent(&state.db, user_id, ticket_id, parent_id)
        .await
        .map_err(map_err)
}

#[server]
pub async fn get_ticket_activity_fn(ticket_id: Uuid) -> Result<TicketActivityDto, ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::tickets::get_ticket_activity(&state.db, user_id, ticket_id)
        .await
        .map_err(map_err)
}

#[server]
pub async fn create_ticket_comment_fn(
    ticket_id: Uuid,
    description: String,
    image_urls: Vec<String>,
) -> Result<Uuid, ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::tickets::create_ticket_comment(
        &state.db,
        &state.config.supabase_url,
        user_id,
        ticket_id,
        &description,
        image_urls,
    )
    .await
    .map_err(map_err)
}

#[server]
pub async fn list_tags_fn() -> Result<Vec<TagDto>, ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::tickets::list_tags(&state.db, user_id)
        .await
        .map_err(map_err)
}

#[server]
pub async fn create_tag_fn(input: TagCreateInput) -> Result<TagDto, ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::tickets::create_tag(&state.db, user_id, input)
        .await
        .map_err(map_err)
}

#[server]
pub async fn update_tag_fn(input: TagUpdateInput) -> Result<TagDto, ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::tickets::update_tag(&state.db, user_id, input)
        .await
        .map_err(map_err)
}

#[server]
pub async fn delete_tag_fn(tag_id: Uuid) -> Result<(), ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::tickets::soft_delete_tag(&state.db, user_id, tag_id)
        .await
        .map_err(map_err)
}

// ── Gates ─────────────────────────────────────────────────────────────────────

#[server]
pub async fn get_gate_overview_fn(stage_id: Uuid) -> Result<GateOverviewDto, ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::gates::get_gate_overview(&state.db, user_id, stage_id)
        .await
        .map_err(map_err)
}

#[server]
pub async fn decide_gate_fn(input: GateDecisionInput) -> Result<(), ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::gates::decide_gate(&state.db, &state.config.supabase_url, user_id, input)
        .await
        .map_err(map_err)
}

#[server]
pub async fn get_gate_comments_fn(gate_id: Uuid) -> Result<Vec<CommentDto>, ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::gates::get_gate_comments(&state.db, user_id, gate_id)
        .await
        .map_err(map_err)
}

#[server]
pub async fn create_gate_comment_fn(
    gate_id: Uuid,
    description: String,
    image_urls: Vec<String>,
) -> Result<Uuid, ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::gates::create_gate_comment(
        &state.db,
        &state.config.supabase_url,
        user_id,
        gate_id,
        &description,
        image_urls,
    )
    .await
    .map_err(map_err)
}

// ── Contracts ─────────────────────────────────────────────────────────────────

#[server]
pub async fn get_contract_detail_fn(project_id: Uuid) -> Result<ContractDetailDto, ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::contracts::get_contract_detail(&state.db, user_id, project_id)
        .await
        .map_err(map_err)
}

#[server]
pub async fn delete_contract_fn(project_id: Uuid) -> Result<(), ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::contracts::delete_contract(&state.db, &state.supabase, user_id, project_id)
        .await
        .map_err(map_err)
}

#[server]
pub async fn approve_contract_fn(
    project_id: Uuid,
    role: ContractRole,
) -> Result<(), ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::contracts::approve_contract(&state.db, user_id, project_id, role)
        .await
        .map_err(map_err)
}

// ── Variables ─────────────────────────────────────────────────────────────────

#[server]
pub async fn list_variables_fn(project_id: Uuid) -> Result<Vec<VariableDto>, ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::variables::list_variables(&state.db, user_id, project_id)
        .await
        .map_err(map_err)
}

#[server]
pub async fn create_variable_fn(input: VariableCreateInput) -> Result<VariableDto, ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::variables::create_variable(&state.db, user_id, input)
        .await
        .map_err(map_err)
}

#[server]
pub async fn update_variable_fn(input: VariableUpdateInput) -> Result<VariableDto, ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::variables::update_variable(&state.db, user_id, input)
        .await
        .map_err(map_err)
}

#[server]
pub async fn toggle_variable_visibility_fn(
    variable_id: Uuid,
    client_visible: bool,
) -> Result<(), ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::variables::toggle_variable_visibility(
        &state.db,
        user_id,
        variable_id,
        client_visible,
    )
    .await
    .map_err(map_err)
}

#[server]
pub async fn delete_variable_fn(variable_id: Uuid) -> Result<(), ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::variables::soft_delete_variable(&state.db, user_id, variable_id)
        .await
        .map_err(map_err)
}

// ── Issues ────────────────────────────────────────────────────────────────────

#[server]
pub async fn list_issues_fn(project_id: Uuid) -> Result<Vec<IssueDto>, ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::issues::list_issues(&state.db, user_id, project_id)
        .await
        .map_err(map_err)
}

#[server]
pub async fn create_issue_fn(input: IssueCreateInput) -> Result<Uuid, ServerFnError> {
    let (state, user_id) = require_ctx()?;
    server::repo::issues::create_issue(&state.db, &state.config.supabase_url, user_id, input)
        .await
        .map_err(map_err)
}
