use crate::api::{login_fn, signup_client_fn, signup_staff_fn};
use crate::shell::use_auth;
use crate::ui::{
    Alert, AlertVariant, Button, ButtonSize, Card, Divider, FormField, Input, PasswordInput,
    PhoneInput,
};
use domain::{ClientSignupInput, LoginInput, StaffSignupInput, field_validation_errors};
use garde::Validate;
use leptos::prelude::*;
use leptos_router::components::A;
use leptos_router::hooks::use_navigate;
use std::collections::HashMap;

#[component]
fn AuthSplitLayout(
    #[prop(into)] portal_label: String,
    #[prop(optional)] sticky_right: bool,
    children: Children,
) -> impl IntoView {
    view! {
        <div class="flex min-h-screen w-full">
            <div class="flex w-full lg:w-[58%] flex-col justify-between bg-background px-10 py-10 min-h-screen">
                <div>
                    <img src="/assets/logo/asceoft-logo-black.svg" alt="Asceoft" width="91" height="18" />
                    <p class="text-[9px] font-semibold tracking-[0.18em] text-gray-400 uppercase mt-1.5">
                        {portal_label}
                    </p>
                </div>

                <div class="my-8 w-full flex-1 flex items-center justify-center">{children()}</div>

                <p class="text-center text-xs text-muted-foreground">
                    "By signing in you agree to Asceoft's "
                    <a href="#" class="underline hover:text-foreground">"Terms of Service"</a>
                    " and "
                    <a href="#" class="underline hover:text-foreground">"Privacy Policy"</a>
                </p>
            </div>

            <div class=format!(
                "hidden lg:flex flex-col items-center justify-center flex-1 relative overflow-hidden bg-navy-900 {}",
                if sticky_right { "sticky top-0 h-screen" } else { "" }
            ) style="background: radial-gradient(ellipse at center, #0f2044 0%, #060D1C 70%);">
                <img src="/assets/logo/asceoft-logo-white.svg" alt="Asceoft" width="162" height="32" />
                <div class="mt-3 w-8 h-[2px] bg-brand-500 rounded-full"></div>
            </div>
        </div>
    }
}

#[component]
pub fn LoginPage() -> impl IntoView {
    let auth = use_auth();
    let navigate = use_navigate();
    let email = RwSignal::new(String::new());
    let password = RwSignal::new(String::new());
    let field_errors = RwSignal::new(HashMap::<String, String>::new());
    let server_error = RwSignal::new(None::<String>);
    let submitting = RwSignal::new(false);

    let err_for = move |k: &'static str| Signal::derive(move || field_errors.get().get(k).cloned());
    let has_err = move |k: &'static str| Signal::derive(move || field_errors.get().contains_key(k));

    let on_submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        server_error.set(None);
        let input = LoginInput {
            email: email.get_untracked(),
            password: password.get_untracked(),
        };
        if let Err(report) = input.validate() {
            field_errors.set(field_validation_errors(&report));
            return;
        }
        field_errors.set(HashMap::new());
        submitting.set(true);
        let nav = navigate.clone();
        leptos::task::spawn_local(async move {
            match login_fn(input).await {
                Ok(profile) => {
                    let is_client = profile.is_client();
                    auth.profile.set(Some(profile));
                    auth.loaded.set(true);
                    nav(
                        if is_client { "/dashboard" } else { "/projects" },
                        Default::default(),
                    );
                }
                Err(err) => server_error.set(Some(err.to_string())),
            }
            submitting.set(false);
        });
    };

    view! {
        <AuthSplitLayout portal_label="Studio Portal">
            <Card class="w-full max-w-[340px] mx-auto rounded-md p-6 shadow-xs">
                <form on:submit=on_submit class="space-y-4" novalidate>
                    <div>
                        <h2 class="text-2xl font-light text-foreground">"Welcome back"</h2>
                        <p class="text-sm text-muted-foreground mt-1">"Sign in to your workspace"</p>
                    </div>

                    <FormField label="Email Address" html_for="login-email" required=true error=err_for("email")>
                        <Input
                            id="login-email"
                            r#type="email"
                            autocomplete="email"
                            placeholder="name@company.com"
                            value=email
                            has_error=has_err("email")
                        />
                    </FormField>

                    <FormField label="Password" html_for="login-password" required=true error=err_for("password")>
                        <PasswordInput
                            id="login-password"
                            value=password
                            placeholder="Enter your password"
                            autocomplete="current-password"
                            has_error=has_err("password")
                        />
                    </FormField>

                    {move || server_error.get().map(|msg| view! {
                        <Alert variant=AlertVariant::Destructive class="px-3 py-2">{msg}</Alert>
                    })}

                    <Button size=ButtonSize::Full attr:r#type="submit" attr:disabled=move || submitting.get()>
                        {move || if submitting.get() { "Logging in…" } else { "Log In" }}
                    </Button>

                    <p class="text-center text-xs text-muted-foreground">
                        "You'll be directed to your dedicated dashboard after signing in"
                    </p>

                    <div class="flex items-center gap-3 my-2">
                        <Divider class="flex-1" />
                        <span class="text-[11px] font-medium text-muted-foreground">"OR"</span>
                        <Divider class="flex-1" />
                    </div>

                    <p class="text-center text-xs text-muted-foreground">
                        "Sign up as: "
                        <A href="/signup/staff" attr:class="font-medium text-brand-600 hover:underline">"Staff"</A>
                        " or "
                        <A href="/signup/client" attr:class="font-medium text-brand-600 hover:underline">"Client"</A>
                    </p>
                </form>
            </Card>
        </AuthSplitLayout>
    }
}

#[component]
fn SignupFormBody(
    id_prefix: &'static str,
    invite_code: RwSignal<String>,
    first_name: RwSignal<String>,
    last_name: RwSignal<String>,
    email: RwSignal<String>,
    phone: RwSignal<String>,
    #[prop(optional)] job_title: Option<RwSignal<String>>,
    password: RwSignal<String>,
    confirm_password: RwSignal<String>,
    field_errors: RwSignal<HashMap<String, String>>,
    server_error: RwSignal<Option<String>>,
    success_msg: RwSignal<Option<String>>,
    submitting: RwSignal<bool>,
    submit_label: &'static str,
    submitting_label: &'static str,
) -> impl IntoView {
    let err_for = move |k: &'static str| Signal::derive(move || field_errors.get().get(k).cloned());
    let has_err = move |k: &'static str| Signal::derive(move || field_errors.get().contains_key(k));

    let invite_id = format!("{id_prefix}-invite");
    let first_id = format!("{id_prefix}-first");
    let last_id = format!("{id_prefix}-last");
    let email_id = format!("{id_prefix}-email");
    let phone_id = format!("{id_prefix}-phone");
    let title_id = format!("{id_prefix}-title");
    let pass_id = format!("{id_prefix}-pass");
    let confirm_id = format!("{id_prefix}-confirm");

    view! {
        <FormField label="Invite Code" html_for=invite_id.clone() required=true error=err_for("invite_code")>
            <Input
                id=invite_id
                autocomplete="off"
                placeholder="e.g. K7Q2M9XWAB"
                class="font-mono uppercase"
                value=invite_code
                has_error=has_err("invite_code")
            />
        </FormField>

        <div class="grid grid-cols-1 sm:grid-cols-2 gap-4">
            <FormField label="First Name" html_for=first_id.clone() required=true error=err_for("first_name")>
                <Input id=first_id autocomplete="given-name" placeholder="Jean" value=first_name has_error=has_err("first_name") />
            </FormField>
            <FormField label="Last Name" html_for=last_id.clone() required=true error=err_for("last_name")>
                <Input id=last_id autocomplete="family-name" placeholder="Gunnhildr" value=last_name has_error=has_err("last_name") />
            </FormField>
        </div>

        <FormField label="Email" html_for=email_id.clone() required=true error=err_for("email")>
            <Input id=email_id r#type="email" autocomplete="email" placeholder="employee@client.com" value=email has_error=has_err("email") />
        </FormField>

        <FormField label="Contact Number" html_for=phone_id.clone() required=true error=err_for("phone")>
            <PhoneInput id=phone_id value=phone has_error=has_err("phone") />
        </FormField>

        {job_title.map(|jt| view! {
            <FormField label="Job Title" html_for=title_id.clone() required=true error=err_for("job_title")>
                <Input id=title_id placeholder="e.g. Product Director" value=jt has_error=has_err("job_title") />
            </FormField>
        })}

        <div class="grid grid-cols-1 sm:grid-cols-2 gap-4">
            <FormField label="Password" html_for=pass_id.clone() required=true error=err_for("password")>
                <PasswordInput
                    id=pass_id
                    value=password
                    placeholder="Create a password"
                    autocomplete="new-password"
                    has_error=has_err("password")
                />
            </FormField>
            <FormField label="Confirm Password" html_for=confirm_id.clone() required=true error=err_for("confirm_password")>
                <PasswordInput
                    id=confirm_id
                    value=confirm_password
                    placeholder="Confirm your password"
                    autocomplete="new-password"
                    has_error=has_err("confirm_password")
                />
            </FormField>
        </div>

        {move || server_error.get().map(|msg| view! {
            <Alert variant=AlertVariant::Destructive class="px-3 py-2">{msg}</Alert>
        })}
        {move || success_msg.get().map(|msg| view! {
            <Alert variant=AlertVariant::Success attr:role="status" class="px-3 py-2">{msg}</Alert>
        })}

        <p class="text-xs text-muted-foreground">
            "By signing up, you agree to our "
            <a href="#" class="underline">"Terms of Service"</a>
            " and "
            <a href="#" class="underline">"Privacy Policy"</a>
        </p>

        <Button size=ButtonSize::Full class="h-10" attr:r#type="submit" attr:disabled=move || submitting.get()>
            {move || if submitting.get() { submitting_label } else { submit_label }}
        </Button>

        <p class="text-center text-xs text-muted-foreground">
            "Already have an account? "
            <A href="/login" attr:class="font-medium text-brand-600 hover:underline">"Sign in"</A>
        </p>
    }
}

#[component]
pub fn StaffSignupPage() -> impl IntoView {
    let auth = use_auth();
    let navigate = use_navigate();

    let invite_code = RwSignal::new(String::new());
    let first_name = RwSignal::new(String::new());
    let last_name = RwSignal::new(String::new());
    let email = RwSignal::new(String::new());
    let phone = RwSignal::new(String::new());
    let job_title = RwSignal::new(String::new());
    let password = RwSignal::new(String::new());
    let confirm_password = RwSignal::new(String::new());

    let field_errors = RwSignal::new(HashMap::<String, String>::new());
    let server_error = RwSignal::new(None::<String>);
    let success_msg = RwSignal::new(None::<String>);
    let submitting = RwSignal::new(false);

    let on_submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        server_error.set(None);
        success_msg.set(None);

        let input = StaffSignupInput {
            first_name: first_name.get_untracked(),
            last_name: last_name.get_untracked(),
            email: email.get_untracked(),
            phone: phone.get_untracked(),
            job_title: job_title.get_untracked(),
            invite_code: invite_code.get_untracked(),
            password: password.get_untracked(),
            confirm_password: confirm_password.get_untracked(),
        };
        if let Err(report) = input.validate() {
            field_errors.set(field_validation_errors(&report));
            return;
        }
        field_errors.set(HashMap::new());
        submitting.set(true);
        let nav = navigate.clone();
        leptos::task::spawn_local(async move {
            match signup_staff_fn(input).await {
                Ok(out) if out.has_session => {
                    auth.refresh.run(());
                    nav("/dashboard", Default::default());
                }
                Ok(out) => success_msg.set(Some(out.message)),
                Err(e) => server_error.set(Some(e.to_string())),
            }
            submitting.set(false);
        });
    };

    view! {
        <AuthSplitLayout portal_label="Studio Portal" sticky_right=true>
            <Card class="w-full max-w-lg mx-auto rounded-md p-6 shadow-xs">
                <h2 class="text-2xl font-light text-foreground">"Create your account"</h2>
                <form on:submit=on_submit class="mt-5 flex flex-col gap-4" novalidate>
                    <SignupFormBody
                        id_prefix="staff"
                        invite_code=invite_code
                        first_name=first_name
                        last_name=last_name
                        email=email
                        phone=phone
                        job_title=job_title
                        password=password
                        confirm_password=confirm_password
                        field_errors=field_errors
                        server_error=server_error
                        success_msg=success_msg
                        submitting=submitting
                        submit_label="Join Workspace"
                        submitting_label="Creating account…"
                    />
                </form>
            </Card>
        </AuthSplitLayout>
    }
}

#[component]
pub fn ClientSignupPage() -> impl IntoView {
    let auth = use_auth();
    let navigate = use_navigate();

    let invite_code = RwSignal::new(String::new());
    let first_name = RwSignal::new(String::new());
    let last_name = RwSignal::new(String::new());
    let email = RwSignal::new(String::new());
    let phone = RwSignal::new(String::new());
    let password = RwSignal::new(String::new());
    let confirm_password = RwSignal::new(String::new());

    let field_errors = RwSignal::new(HashMap::<String, String>::new());
    let server_error = RwSignal::new(None::<String>);
    let success_msg = RwSignal::new(None::<String>);
    let submitting = RwSignal::new(false);

    let on_submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        server_error.set(None);
        success_msg.set(None);

        let input = ClientSignupInput {
            first_name: first_name.get_untracked(),
            last_name: last_name.get_untracked(),
            email: email.get_untracked(),
            phone: phone.get_untracked(),
            invite_code: invite_code.get_untracked(),
            password: password.get_untracked(),
            confirm_password: confirm_password.get_untracked(),
        };
        if let Err(report) = input.validate() {
            field_errors.set(field_validation_errors(&report));
            return;
        }
        field_errors.set(HashMap::new());
        submitting.set(true);
        let nav = navigate.clone();
        leptos::task::spawn_local(async move {
            match signup_client_fn(input).await {
                Ok(out) if out.has_session => {
                    auth.refresh.run(());
                    nav("/dashboard", Default::default());
                }
                Ok(out) => success_msg.set(Some(out.message)),
                Err(e) => server_error.set(Some(e.to_string())),
            }
            submitting.set(false);
        });
    };

    view! {
        <AuthSplitLayout portal_label="Client Portal" sticky_right=true>
            <Card class="w-full max-w-lg mx-auto rounded-md p-6 shadow-xs">
                <h2 class="text-2xl font-light text-foreground">"Create your account"</h2>
                <p class="text-sm text-gray-400 mt-1">"Use the invite code from your project owner"</p>
                <form on:submit=on_submit class="mt-5 flex flex-col gap-4" novalidate>
                    <SignupFormBody
                        id_prefix="client"
                        invite_code=invite_code
                        first_name=first_name
                        last_name=last_name
                        email=email
                        phone=phone
                        password=password
                        confirm_password=confirm_password
                        field_errors=field_errors
                        server_error=server_error
                        success_msg=success_msg
                        submitting=submitting
                        submit_label="Create Account"
                        submitting_label="Registering…"
                    />
                </form>
            </Card>
        </AuthSplitLayout>
    }
}
