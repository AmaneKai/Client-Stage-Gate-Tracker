-- Canonical local PostgreSQL schema for Client Stage Gate Tracker
-- Matches crates/entity/src/ 1:1. Applied automatically by scripts/dev-up.sh.

CREATE EXTENSION IF NOT EXISTS pg_trgm WITH SCHEMA public;

--
-- PostgreSQL database dump
--


-- Dumped from database version 17.12
-- Dumped by pg_dump version 17.12

SET statement_timeout = 0;
SET lock_timeout = 0;
SET idle_in_transaction_session_timeout = 0;
SET transaction_timeout = 0;
SET client_encoding = 'UTF8';
SET standard_conforming_strings = on;
SELECT pg_catalog.set_config('search_path', '', false);
SET check_function_bodies = false;
SET xmloption = content;
SET client_min_messages = warning;
SET row_security = off;

--
-- Name: public; Type: SCHEMA; Schema: -; Owner: -
--

CREATE SCHEMA IF NOT EXISTS public;


--
-- Name: SCHEMA public; Type: COMMENT; Schema: -; Owner: -
--

COMMENT ON SCHEMA public IS 'standard public schema';


--
-- Name: ApiMethod; Type: TYPE; Schema: public; Owner: -
--

CREATE TYPE public."ApiMethod" AS ENUM (
    'GET',
    'POST',
    'PUT',
    'DELETE'
);


--
-- Name: CommentParentType; Type: TYPE; Schema: public; Owner: -
--

CREATE TYPE public."CommentParentType" AS ENUM (
    'TICKET_COMMENT',
    'GATE_COMMENT'
);


--
-- Name: GateStatus; Type: TYPE; Schema: public; Owner: -
--

CREATE TYPE public."GateStatus" AS ENUM (
    'PENDING',
    'APPROVED',
    'REJECTED'
);


--
-- Name: ImageParentType; Type: TYPE; Schema: public; Owner: -
--

CREATE TYPE public."ImageParentType" AS ENUM (
    'TICKET',
    'TICKET_COMMENT',
    'GATE_COMMENT',
    'PROFILE',
    'ISSUE_STEP'
);


--
-- Name: IssueStatus; Type: TYPE; Schema: public; Owner: -
--

CREATE TYPE public."IssueStatus" AS ENUM (
    'UNLINKED',
    'LINKED',
    'RESOLVED'
);


--
-- Name: IssueUrgency; Type: TYPE; Schema: public; Owner: -
--

CREATE TYPE public."IssueUrgency" AS ENUM (
    'LOW',
    'MEDIUM',
    'HIGH'
);


--
-- Name: ProjectStatus; Type: TYPE; Schema: public; Owner: -
--

CREATE TYPE public."ProjectStatus" AS ENUM (
    'ACTIVE',
    'PENDING',
    'COMPLETED'
);


--
-- Name: VariableType; Type: TYPE; Schema: public; Owner: -
--

CREATE TYPE public."VariableType" AS ENUM (
    'LINK',
    'CREDENTIAL',
    'REPOSITORY'
);


--
-- Name: action; Type: TYPE; Schema: public; Owner: -
--

CREATE TYPE public.action AS ENUM (
    'CREATED',
    'FINISHED',
    'UPDATED_STATUS',
    'RENAMED',
    'COMMENT_ADDED',
    'ASSIGNED',
    'UNASSIGNED',
    'DELETE',
    'WATCHER_CHANGED'
);


--
-- Name: status; Type: TYPE; Schema: public; Owner: -
--

CREATE TYPE public.status AS ENUM (
    'PENDING',
    'IN_PROGRESS',
    'FINISHED'
);


SET default_tablespace = '';

SET default_table_access_method = heap;

--
-- Name: Clients; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public."Clients" (
    client_id uuid DEFAULT gen_random_uuid() NOT NULL,
    client_name text NOT NULL,
    tin text NOT NULL,
    billing_address text NOT NULL,
    is_deleted boolean DEFAULT false NOT NULL,
    deleted_at timestamp(6) with time zone,
    invite_code_hash character varying(64),
    email text DEFAULT ''::text NOT NULL,
    phone text DEFAULT ''::text NOT NULL
);


--
-- Name: Comments; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public."Comments" (
    comment_id uuid DEFAULT gen_random_uuid() NOT NULL,
    creation_date timestamp(6) with time zone DEFAULT (now() AT TIME ZONE 'utc'::text) NOT NULL,
    profile_id uuid NOT NULL,
    description text NOT NULL,
    parent_type public."CommentParentType" NOT NULL,
    parent_id uuid NOT NULL,
    is_deleted boolean DEFAULT false NOT NULL,
    deleted_at timestamp(6) with time zone
);


--
-- Name: Contracts; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public."Contracts" (
    contract_id uuid DEFAULT gen_random_uuid() NOT NULL,
    project_id uuid NOT NULL,
    client_id uuid NOT NULL,
    file_path text,
    client_signature text,
    is_deleted boolean DEFAULT false NOT NULL,
    deleted_at timestamp(6) with time zone,
    project_owner_signature text,
    client_signed_at timestamp(6) with time zone,
    project_owner_signed_at timestamp(6) with time zone,
    contract_name text,
    client_initials text,
    project_owner_initials text
);


--
-- Name: Department; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public."Department" (
    department_id uuid DEFAULT gen_random_uuid() NOT NULL,
    name text NOT NULL,
    is_deleted boolean DEFAULT false NOT NULL,
    deleted_at timestamp(6) with time zone,
    invite_code_hash character varying(64)
);


--
-- Name: Gates; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public."Gates" (
    gate_id uuid DEFAULT gen_random_uuid() NOT NULL,
    number integer,
    stage_id uuid NOT NULL,
    status public."GateStatus" DEFAULT 'PENDING'::public."GateStatus" NOT NULL,
    comment_id uuid
);


--
-- Name: HistoryEvent; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public."HistoryEvent" (
    history_event_id uuid DEFAULT gen_random_uuid() NOT NULL,
    action public.action NOT NULL,
    performed_at timestamp(6) with time zone DEFAULT (now() AT TIME ZONE 'utc'::text) NOT NULL,
    ticket_id uuid NOT NULL,
    target_profile_id uuid,
    performed_by uuid NOT NULL,
    details text
);


--
-- Name: Images; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public."Images" (
    image_id uuid DEFAULT gen_random_uuid() NOT NULL,
    image_src text NOT NULL,
    parent_type public."ImageParentType" NOT NULL,
    parent_id uuid NOT NULL,
    is_deleted boolean DEFAULT false NOT NULL,
    deleted_at timestamp(6) with time zone
);


--
-- Name: IssueSteps; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public."IssueSteps" (
    issue_id uuid NOT NULL,
    number integer NOT NULL,
    step text NOT NULL,
    image text
);


--
-- Name: Issues; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public."Issues" (
    issue_id uuid DEFAULT gen_random_uuid() NOT NULL,
    name text NOT NULL,
    type text NOT NULL,
    description text,
    urgency public."IssueUrgency" NOT NULL,
    system_environment text,
    time_of_error timestamp(6) with time zone,
    project_id uuid NOT NULL,
    reported_by uuid,
    reported_at timestamp(6) with time zone DEFAULT now() NOT NULL,
    status public."IssueStatus" DEFAULT 'UNLINKED'::public."IssueStatus" NOT NULL
);


--
-- Name: Modules; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public."Modules" (
    module_id uuid DEFAULT gen_random_uuid() NOT NULL,
    name text NOT NULL,
    phase_id uuid NOT NULL,
    is_deleted boolean DEFAULT false NOT NULL,
    deleted_at timestamp(6) with time zone,
    plan_start_at timestamp(6) with time zone DEFAULT now() NOT NULL,
    plan_end_at timestamp(6) with time zone DEFAULT now() NOT NULL,
    actual_start_at timestamp(6) with time zone,
    actual_end_at timestamp(6) with time zone
);


--
-- Name: Permissions; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public."Permissions" (
    permission_id uuid DEFAULT gen_random_uuid() NOT NULL,
    resource text NOT NULL,
    action text NOT NULL
);


--
-- Name: Phases; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public."Phases" (
    phase_id uuid DEFAULT gen_random_uuid() NOT NULL,
    number integer,
    name text NOT NULL,
    stage_id uuid NOT NULL,
    is_deleted boolean DEFAULT false NOT NULL,
    deleted_at timestamp(6) with time zone,
    description text,
    plan_start_at timestamp(6) with time zone DEFAULT now() NOT NULL,
    plan_end_at timestamp(6) with time zone DEFAULT now() NOT NULL,
    actual_start_at timestamp(6) with time zone,
    actual_end_at timestamp(6) with time zone,
    sort_key text
);


--
-- Name: Profiles; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public."Profiles" (
    profile_id uuid DEFAULT gen_random_uuid() NOT NULL,
    image_id uuid,
    client_id uuid,
    department_id uuid,
    email text NOT NULL,
    phone text,
    first_name text NOT NULL,
    last_name text NOT NULL,
    job_title text,
    is_deleted boolean DEFAULT false NOT NULL,
    deleted_at timestamp(6) with time zone
);


--
-- Name: Projects; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public."Projects" (
    project_id uuid DEFAULT gen_random_uuid() NOT NULL,
    is_deleted boolean DEFAULT false NOT NULL,
    deleted_at timestamp(6) with time zone,
    name text NOT NULL,
    description text,
    status public."ProjectStatus" DEFAULT 'PENDING'::public."ProjectStatus" NOT NULL,
    plan_start_at timestamp(6) with time zone DEFAULT now() NOT NULL,
    plan_end_at timestamp(6) with time zone DEFAULT now() NOT NULL,
    actual_start_at timestamp(6) with time zone,
    actual_end_at timestamp(6) with time zone
);


--
-- Name: RoleAssignments; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public."RoleAssignments" (
    role_id uuid NOT NULL,
    user_id uuid NOT NULL,
    project_id uuid NOT NULL
);


--
-- Name: RolePermissions; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public."RolePermissions" (
    role_id uuid NOT NULL,
    permission_id uuid NOT NULL
);


--
-- Name: Roles; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public."Roles" (
    role_id uuid DEFAULT gen_random_uuid() NOT NULL,
    name text NOT NULL
);


--
-- Name: Stages; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public."Stages" (
    stage_id uuid DEFAULT gen_random_uuid() NOT NULL,
    number integer,
    name text NOT NULL,
    project_id uuid NOT NULL,
    is_deleted boolean DEFAULT false NOT NULL,
    deleted_at timestamp(6) with time zone,
    description text,
    plan_start_at timestamp(6) with time zone DEFAULT now() NOT NULL,
    plan_end_at timestamp(6) with time zone DEFAULT now() NOT NULL,
    actual_start_at timestamp(6) with time zone,
    actual_end_at timestamp(6) with time zone
);


--
-- Name: Tags; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public."Tags" (
    tag_id uuid DEFAULT gen_random_uuid() NOT NULL,
    name text NOT NULL,
    description text,
    color text,
    is_deleted boolean DEFAULT false NOT NULL,
    deleted_at timestamp(6) with time zone,
    is_protected boolean DEFAULT false NOT NULL
);


--
-- Name: TicketAssigned; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public."TicketAssigned" (
    ticket_id uuid NOT NULL,
    profile_id uuid NOT NULL,
    assigned_date timestamp(6) with time zone DEFAULT (now() AT TIME ZONE 'utc'::text) NOT NULL
);


--
-- Name: TicketTags; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public."TicketTags" (
    ticket_id uuid NOT NULL,
    tag_id uuid NOT NULL
);


--
-- Name: Tickets; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public."Tickets" (
    ticket_id uuid DEFAULT gen_random_uuid() NOT NULL,
    assignment_date timestamp(6) with time zone DEFAULT (now() AT TIME ZONE 'utc'::text) NOT NULL,
    name text NOT NULL,
    description text,
    status public.status DEFAULT 'PENDING'::public.status NOT NULL,
    workflow_id uuid NOT NULL,
    is_deleted boolean DEFAULT false NOT NULL,
    deleted_at timestamp(6) with time zone,
    watcher_id uuid,
    api_route text,
    api_method public."ApiMethod",
    parent_id uuid,
    issue_id uuid,
    plan_start_at timestamp(6) with time zone,
    plan_end_at timestamp(6) with time zone DEFAULT now() NOT NULL,
    actual_start_at timestamp(6) with time zone,
    actual_end_at timestamp(6) with time zone
);


--
-- Name: Variables; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public."Variables" (
    variable_id uuid DEFAULT gen_random_uuid() NOT NULL,
    project_id uuid NOT NULL,
    name text NOT NULL,
    type public."VariableType" NOT NULL,
    value text NOT NULL,
    client_visible boolean DEFAULT false NOT NULL,
    notes_team text DEFAULT ''::text NOT NULL,
    notes_client text DEFAULT ''::text NOT NULL,
    created_at timestamp(6) with time zone DEFAULT now() NOT NULL,
    is_deleted boolean DEFAULT false NOT NULL,
    deleted_at timestamp(6) with time zone
);


--
-- Name: Workflows; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public."Workflows" (
    workflow_id uuid DEFAULT gen_random_uuid() NOT NULL,
    name text NOT NULL,
    is_approved boolean DEFAULT false NOT NULL,
    module_id uuid NOT NULL,
    is_deleted boolean DEFAULT false NOT NULL,
    deleted_at timestamp(6) with time zone,
    number integer,
    plan_start_at timestamp(6) with time zone DEFAULT now() NOT NULL,
    plan_end_at timestamp(6) with time zone DEFAULT now() NOT NULL,
    actual_start_at timestamp(6) with time zone,
    actual_end_at timestamp(6) with time zone,
    sort_key text
);


--
-- Name: Clients Clients_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."Clients"
    ADD CONSTRAINT "Clients_pkey" PRIMARY KEY (client_id);


--
-- Name: Comments Comments_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."Comments"
    ADD CONSTRAINT "Comments_pkey" PRIMARY KEY (comment_id);


--
-- Name: Contracts Contracts_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."Contracts"
    ADD CONSTRAINT "Contracts_pkey" PRIMARY KEY (contract_id);


--
-- Name: Department Department_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."Department"
    ADD CONSTRAINT "Department_pkey" PRIMARY KEY (department_id);


--
-- Name: Gates Gates_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."Gates"
    ADD CONSTRAINT "Gates_pkey" PRIMARY KEY (gate_id);


--
-- Name: HistoryEvent HistoryEvent_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."HistoryEvent"
    ADD CONSTRAINT "HistoryEvent_pkey" PRIMARY KEY (history_event_id);


--
-- Name: Images Images_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."Images"
    ADD CONSTRAINT "Images_pkey" PRIMARY KEY (image_id);


--
-- Name: IssueSteps IssueSteps_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."IssueSteps"
    ADD CONSTRAINT "IssueSteps_pkey" PRIMARY KEY (issue_id, number);


--
-- Name: Issues Issues_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."Issues"
    ADD CONSTRAINT "Issues_pkey" PRIMARY KEY (issue_id);


--
-- Name: Modules Modules_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."Modules"
    ADD CONSTRAINT "Modules_pkey" PRIMARY KEY (module_id);


--
-- Name: Permissions Permissions_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."Permissions"
    ADD CONSTRAINT "Permissions_pkey" PRIMARY KEY (permission_id);


--
-- Name: Phases Phases_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."Phases"
    ADD CONSTRAINT "Phases_pkey" PRIMARY KEY (phase_id);


--
-- Name: Profiles Profiles_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."Profiles"
    ADD CONSTRAINT "Profiles_pkey" PRIMARY KEY (profile_id);


--
-- Name: Projects Projects_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."Projects"
    ADD CONSTRAINT "Projects_pkey" PRIMARY KEY (project_id);


--
-- Name: RoleAssignments RoleAssignments_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."RoleAssignments"
    ADD CONSTRAINT "RoleAssignments_pkey" PRIMARY KEY (role_id, user_id, project_id);


--
-- Name: RolePermissions RolePermissions_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."RolePermissions"
    ADD CONSTRAINT "RolePermissions_pkey" PRIMARY KEY (role_id, permission_id);


--
-- Name: Roles Roles_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."Roles"
    ADD CONSTRAINT "Roles_pkey" PRIMARY KEY (role_id);


--
-- Name: Stages Stages_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."Stages"
    ADD CONSTRAINT "Stages_pkey" PRIMARY KEY (stage_id);


--
-- Name: Tags Tags_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."Tags"
    ADD CONSTRAINT "Tags_pkey" PRIMARY KEY (tag_id);


--
-- Name: TicketAssigned TicketAssigned_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."TicketAssigned"
    ADD CONSTRAINT "TicketAssigned_pkey" PRIMARY KEY (ticket_id, profile_id);


--
-- Name: TicketTags TicketTags_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."TicketTags"
    ADD CONSTRAINT "TicketTags_pkey" PRIMARY KEY (ticket_id, tag_id);


--
-- Name: Tickets Tickets_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."Tickets"
    ADD CONSTRAINT "Tickets_pkey" PRIMARY KEY (ticket_id);


--
-- Name: Variables Variables_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."Variables"
    ADD CONSTRAINT "Variables_pkey" PRIMARY KEY (variable_id);


--
-- Name: Workflows Workflows_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."Workflows"
    ADD CONSTRAINT "Workflows_pkey" PRIMARY KEY (workflow_id);


--
-- Name: Clients_invite_code_hash_key; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX "Clients_invite_code_hash_key" ON public."Clients" USING btree (invite_code_hash);


--
-- Name: Clients_tin_key; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX "Clients_tin_key" ON public."Clients" USING btree (tin);


--
-- Name: Comments_parent_type_parent_id_is_deleted_idx; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX "Comments_parent_type_parent_id_is_deleted_idx" ON public."Comments" USING btree (parent_type, parent_id, is_deleted);


--
-- Name: Contracts_contract_name_key; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX "Contracts_contract_name_key" ON public."Contracts" USING btree (contract_name);


--
-- Name: Contracts_file_path_key; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX "Contracts_file_path_key" ON public."Contracts" USING btree (file_path);


--
-- Name: Contracts_project_id_key; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX "Contracts_project_id_key" ON public."Contracts" USING btree (project_id);


--
-- Name: Department_invite_code_hash_key; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX "Department_invite_code_hash_key" ON public."Department" USING btree (invite_code_hash);


--
-- Name: Department_name_key; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX "Department_name_key" ON public."Department" USING btree (name);


--
-- Name: Gates_comment_id_key; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX "Gates_comment_id_key" ON public."Gates" USING btree (comment_id);


--
-- Name: Gates_stage_id_idx; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX "Gates_stage_id_idx" ON public."Gates" USING btree (stage_id);


--
-- Name: HistoryEvent_ticket_id_idx; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX "HistoryEvent_ticket_id_idx" ON public."HistoryEvent" USING btree (ticket_id);


--
-- Name: Images_image_src_key; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX "Images_image_src_key" ON public."Images" USING btree (image_src);


--
-- Name: Images_parent_type_parent_id_is_deleted_idx; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX "Images_parent_type_parent_id_is_deleted_idx" ON public."Images" USING btree (parent_type, parent_id, is_deleted);


--
-- Name: Issues_project_id_idx; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX "Issues_project_id_idx" ON public."Issues" USING btree (project_id);


--
-- Name: Modules_phase_id_is_deleted_idx; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX "Modules_phase_id_is_deleted_idx" ON public."Modules" USING btree (phase_id, is_deleted);


--
-- Name: Permissions_resource_action_key; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX "Permissions_resource_action_key" ON public."Permissions" USING btree (resource, action);


--
-- Name: Phases_stage_id_is_deleted_idx; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX "Phases_stage_id_is_deleted_idx" ON public."Phases" USING btree (stage_id, is_deleted);


--
-- Name: Phases_stage_id_number_key; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX "Phases_stage_id_number_key" ON public."Phases" USING btree (stage_id, number) WHERE (is_deleted = false);


--
-- Name: Profiles_email_trgm_idx; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX "Profiles_email_trgm_idx" ON public."Profiles" USING gin (email public.gin_trgm_ops);


--
-- Name: Profiles_first_name_trgm_idx; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX "Profiles_first_name_trgm_idx" ON public."Profiles" USING gin (first_name public.gin_trgm_ops);


--
-- Name: Profiles_last_name_trgm_idx; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX "Profiles_last_name_trgm_idx" ON public."Profiles" USING gin (last_name public.gin_trgm_ops);


--
-- Name: RoleAssignments_project_id_idx; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX "RoleAssignments_project_id_idx" ON public."RoleAssignments" USING btree (project_id);


--
-- Name: Roles_name_key; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX "Roles_name_key" ON public."Roles" USING btree (name);


--
-- Name: Stages_project_id_is_deleted_idx; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX "Stages_project_id_is_deleted_idx" ON public."Stages" USING btree (project_id, is_deleted);


--
-- Name: Stages_project_id_number_key; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX "Stages_project_id_number_key" ON public."Stages" USING btree (project_id, number) WHERE (is_deleted = false);


--
-- Name: Tags_tag_key; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX "Tags_tag_key" ON public."Tags" USING btree (name);


--
-- Name: Tickets_issue_id_key; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX "Tickets_issue_id_key" ON public."Tickets" USING btree (issue_id);


--
-- Name: Tickets_parent_id_idx; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX "Tickets_parent_id_idx" ON public."Tickets" USING btree (parent_id);


--
-- Name: Tickets_status_is_deleted_idx; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX "Tickets_status_is_deleted_idx" ON public."Tickets" USING btree (status, is_deleted);


--
-- Name: Tickets_workflow_id_is_deleted_idx; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX "Tickets_workflow_id_is_deleted_idx" ON public."Tickets" USING btree (workflow_id, is_deleted);


--
-- Name: Tickets_workflow_id_status_idx; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX "Tickets_workflow_id_status_idx" ON public."Tickets" USING btree (workflow_id, status);


--
-- Name: Users_email_key; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX "Users_email_key" ON public."Profiles" USING btree (email);


--
-- Name: Users_phone_key; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX "Users_phone_key" ON public."Profiles" USING btree (phone);


--
-- Name: Variables_project_id_is_deleted_idx; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX "Variables_project_id_is_deleted_idx" ON public."Variables" USING btree (project_id, is_deleted);


--
-- Name: Workflows_module_id_is_deleted_idx; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX "Workflows_module_id_is_deleted_idx" ON public."Workflows" USING btree (module_id, is_deleted);


--
-- Name: unique_workflow_number_module; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX unique_workflow_number_module ON public."Workflows" USING btree (number, module_id) WHERE (is_deleted = false);


--
-- Name: Comments Comments_profile_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."Comments"
    ADD CONSTRAINT "Comments_profile_id_fkey" FOREIGN KEY (profile_id) REFERENCES public."Profiles"(profile_id);


--
-- Name: Contracts Contracts_client_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."Contracts"
    ADD CONSTRAINT "Contracts_client_id_fkey" FOREIGN KEY (client_id) REFERENCES public."Clients"(client_id);


--
-- Name: Contracts Contracts_project_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."Contracts"
    ADD CONSTRAINT "Contracts_project_id_fkey" FOREIGN KEY (project_id) REFERENCES public."Projects"(project_id);


--
-- Name: Gates Gates_comment_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."Gates"
    ADD CONSTRAINT "Gates_comment_id_fkey" FOREIGN KEY (comment_id) REFERENCES public."Comments"(comment_id);


--
-- Name: Gates Gates_stage_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."Gates"
    ADD CONSTRAINT "Gates_stage_id_fkey" FOREIGN KEY (stage_id) REFERENCES public."Stages"(stage_id);


--
-- Name: HistoryEvent HistoryEvent_performed_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."HistoryEvent"
    ADD CONSTRAINT "HistoryEvent_performed_by_fkey" FOREIGN KEY (performed_by) REFERENCES public."Profiles"(profile_id);


--
-- Name: HistoryEvent HistoryEvent_target_profile_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."HistoryEvent"
    ADD CONSTRAINT "HistoryEvent_target_profile_id_fkey" FOREIGN KEY (target_profile_id) REFERENCES public."Profiles"(profile_id);


--
-- Name: HistoryEvent HistoryEvent_ticket_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."HistoryEvent"
    ADD CONSTRAINT "HistoryEvent_ticket_id_fkey" FOREIGN KEY (ticket_id) REFERENCES public."Tickets"(ticket_id);


--
-- Name: IssueSteps IssueSteps_issue_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."IssueSteps"
    ADD CONSTRAINT "IssueSteps_issue_id_fkey" FOREIGN KEY (issue_id) REFERENCES public."Issues"(issue_id);


--
-- Name: Issues Issues_project_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."Issues"
    ADD CONSTRAINT "Issues_project_id_fkey" FOREIGN KEY (project_id) REFERENCES public."Projects"(project_id);


--
-- Name: Issues Issues_reported_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."Issues"
    ADD CONSTRAINT "Issues_reported_by_fkey" FOREIGN KEY (reported_by) REFERENCES public."Profiles"(profile_id);


--
-- Name: Modules Modules_phase_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."Modules"
    ADD CONSTRAINT "Modules_phase_id_fkey" FOREIGN KEY (phase_id) REFERENCES public."Phases"(phase_id);


--
-- Name: Phases Phases_stage_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."Phases"
    ADD CONSTRAINT "Phases_stage_id_fkey" FOREIGN KEY (stage_id) REFERENCES public."Stages"(stage_id);


--
-- Name: RoleAssignments RoleAssignments_project_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."RoleAssignments"
    ADD CONSTRAINT "RoleAssignments_project_id_fkey" FOREIGN KEY (project_id) REFERENCES public."Projects"(project_id);


--
-- Name: RoleAssignments RoleAssignments_role_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."RoleAssignments"
    ADD CONSTRAINT "RoleAssignments_role_id_fkey" FOREIGN KEY (role_id) REFERENCES public."Roles"(role_id);


--
-- Name: RoleAssignments RoleAssignments_user_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."RoleAssignments"
    ADD CONSTRAINT "RoleAssignments_user_id_fkey" FOREIGN KEY (user_id) REFERENCES public."Profiles"(profile_id);


--
-- Name: RolePermissions RolePermissions_permission_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."RolePermissions"
    ADD CONSTRAINT "RolePermissions_permission_id_fkey" FOREIGN KEY (permission_id) REFERENCES public."Permissions"(permission_id);


--
-- Name: RolePermissions RolePermissions_role_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."RolePermissions"
    ADD CONSTRAINT "RolePermissions_role_id_fkey" FOREIGN KEY (role_id) REFERENCES public."Roles"(role_id);


--
-- Name: Stages Stages_project_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."Stages"
    ADD CONSTRAINT "Stages_project_id_fkey" FOREIGN KEY (project_id) REFERENCES public."Projects"(project_id);


--
-- Name: TicketAssigned TicketAssigned_ticket_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."TicketAssigned"
    ADD CONSTRAINT "TicketAssigned_ticket_id_fkey" FOREIGN KEY (ticket_id) REFERENCES public."Tickets"(ticket_id);


--
-- Name: TicketAssigned TicketAssigned_user_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."TicketAssigned"
    ADD CONSTRAINT "TicketAssigned_user_id_fkey" FOREIGN KEY (profile_id) REFERENCES public."Profiles"(profile_id);


--
-- Name: TicketTags TicketTags_tag_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."TicketTags"
    ADD CONSTRAINT "TicketTags_tag_id_fkey" FOREIGN KEY (tag_id) REFERENCES public."Tags"(tag_id);


--
-- Name: TicketTags TicketTags_ticket_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."TicketTags"
    ADD CONSTRAINT "TicketTags_ticket_id_fkey" FOREIGN KEY (ticket_id) REFERENCES public."Tickets"(ticket_id);


--
-- Name: Tickets Tickets_issue_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."Tickets"
    ADD CONSTRAINT "Tickets_issue_id_fkey" FOREIGN KEY (issue_id) REFERENCES public."Issues"(issue_id);


--
-- Name: Tickets Tickets_parent_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."Tickets"
    ADD CONSTRAINT "Tickets_parent_id_fkey" FOREIGN KEY (parent_id) REFERENCES public."Tickets"(ticket_id);


--
-- Name: Tickets Tickets_watcher_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."Tickets"
    ADD CONSTRAINT "Tickets_watcher_id_fkey" FOREIGN KEY (watcher_id) REFERENCES public."Profiles"(profile_id);


--
-- Name: Tickets Tickets_workflow_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."Tickets"
    ADD CONSTRAINT "Tickets_workflow_id_fkey" FOREIGN KEY (workflow_id) REFERENCES public."Workflows"(workflow_id);


--
-- Name: Profiles Users_client_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."Profiles"
    ADD CONSTRAINT "Users_client_id_fkey" FOREIGN KEY (client_id) REFERENCES public."Clients"(client_id);


--
-- Name: Profiles Users_department_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."Profiles"
    ADD CONSTRAINT "Users_department_id_fkey" FOREIGN KEY (department_id) REFERENCES public."Department"(department_id);


--
-- Name: Profiles Users_image_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."Profiles"
    ADD CONSTRAINT "Users_image_id_fkey" FOREIGN KEY (image_id) REFERENCES public."Images"(image_id);


--
-- Name: Profiles Users_user_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."Profiles"
    ADD CONSTRAINT "Users_user_id_fkey" FOREIGN KEY (profile_id) REFERENCES auth.users(id);


--
-- Name: Variables Variables_project_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."Variables"
    ADD CONSTRAINT "Variables_project_id_fkey" FOREIGN KEY (project_id) REFERENCES public."Projects"(project_id);


--
-- Name: Workflows Workflows_module_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."Workflows"
    ADD CONSTRAINT "Workflows_module_id_fkey" FOREIGN KEY (module_id) REFERENCES public."Modules"(module_id);


--
-- PostgreSQL database dump complete
--


