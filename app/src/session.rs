use auth::{AuthClient, AuthTokens};
use gpui_kit::{AppContext, Context, Entity, Task, TaskExt, private::serde_json};
use std::sync::Arc;

const KEYCHAIN_URL: &str = "https://auth.spacetimedb.com/oidc";

pub enum SessionState {
    CheckingSavedCredentials {
        _task: Task<()>,
    },
    Unauthenticated {
        error: Option<String>,
    },
    LoggingIn {
        _task: Task<()>,
    },
    Authenticated {
        tokens: AuthTokens,
        db: Entity<() /* TODO */>,
    },
}

pub struct Session {
    auth_client: Arc<AuthClient>, // Always present!
    pub state: SessionState,
}

impl Session {
    pub fn new(auth_client: Arc<AuthClient>, cx: &mut Context<Self>) -> Self {
        let client = auth_client.clone();
        let read_keychain = cx.read_credentials(KEYCHAIN_URL);

        let task = cx.spawn(async move |this, cx| {
            // 1. Read saved JSON tokens from OS keychain
            let saved_tokens: Option<AuthTokens> = match read_keychain.await {
                Ok(Some((_, bytes))) => serde_json::from_slice(&bytes).ok(),
                _ => None,
            };

            let Some(saved_tokens) = saved_tokens else {
                let _ = this.update(cx, |s, cx| s.set_unauthenticated(None, cx));
                return;
            };

            // 2. Check expiry / refresh in background (discovers OIDC only if refresh is needed!)
            let fresh_result = cx
                .background_executor()
                .spawn(async move { client.ensure_fresh(saved_tokens).await })
                .await;

            // 3. Transition state on GPUI main thread
            let _ = this.update(cx, |session, cx| match fresh_result {
                Ok(tokens) => session.set_authenticated(tokens, cx),
                Err(_) => {
                    cx.delete_credentials(KEYCHAIN_URL).detach_and_log_err(cx);
                    session.set_unauthenticated(None, cx);
                }
            });
        });

        Self {
            auth_client,
            state: SessionState::CheckingSavedCredentials { _task: task },
        }
    }

    pub fn start_login(&mut self, cx: &mut Context<Self>) {
        if matches!(self.state, SessionState::LoggingIn { .. }) {
            return;
        }

        let client = self.auth_client.clone();
        let login_work = cx
            .background_executor()
            .spawn(async move { client.login().await });

        let task = cx.spawn(async move |this, cx| {
            let result = login_work.await;
            let _ = this.update(cx, |session, cx| match result {
                Ok(tokens) => {
                    cx.activate(true);
                    session.set_authenticated(tokens, cx);
                }
                Err(err) => session.set_unauthenticated(Some(err.to_string()), cx),
            });
        });

        self.state = SessionState::LoggingIn { _task: task };
        cx.notify();
    }

    pub fn cancel_login(&mut self, cx: &mut Context<Self>) {
        self.set_unauthenticated(None, cx);
    }

    pub fn logout(&mut self, cx: &mut Context<Self>) {
        cx.delete_credentials(KEYCHAIN_URL).detach_and_log_err(cx);
        self.set_unauthenticated(None, cx);
    }

    fn set_authenticated(&mut self, tokens: AuthTokens, cx: &mut Context<Self>) {
        if let Ok(bytes) = serde_json::to_vec(&tokens) {
            cx.write_credentials(KEYCHAIN_URL, "session", &bytes)
                .detach_and_log_err(cx);
        }

        let db = cx.new(|cx| todo!());
        self.state = SessionState::Authenticated { tokens, db };
        cx.notify();
    }

    fn set_unauthenticated(&mut self, error: Option<String>, cx: &mut Context<Self>) {
        self.state = SessionState::Unauthenticated { error };
        cx.notify();
    }
}
