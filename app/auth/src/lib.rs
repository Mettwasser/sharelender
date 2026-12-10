use std::{
    fmt,
    net::SocketAddr,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result, bail};
use async_compat::Compat;
use openidconnect::{
    AuthorizationCode, ClientId, CsrfToken, IssuerUrl, Nonce, OAuth2TokenResponse,
    PkceCodeChallenge, PkceCodeVerifier, RedirectUrl, RefreshToken, Scope, TokenResponse,
    core::{CoreAuthenticationFlow, CoreClient, CoreProviderMetadata},
    reqwest,
};
use serde::{Deserialize, Serialize};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    time::timeout,
};
use url::Url;

const CALLBACK_TIMEOUT: Duration = Duration::from_secs(180);
const SOCKET_READ_TIMEOUT: Duration = Duration::from_secs(2);
const HTTP_TIMEOUT: Duration = Duration::from_secs(15);
const EXPIRY_LEEWAY_SECS: i64 = 60;

type OidcClient = CoreClient<
    openidconnect::EndpointSet,
    openidconnect::EndpointNotSet,
    openidconnect::EndpointNotSet,
    openidconnect::EndpointNotSet,
    openidconnect::EndpointMaybeSet,
    openidconnect::EndpointMaybeSet,
>;

#[derive(Clone, Serialize, Deserialize)]
pub struct AuthTokens {
    pub id_token: Box<str>,
    pub access_token: Box<str>,
    pub refresh_token: Box<str>,
    pub expires_at_unix: i64,
}

impl fmt::Debug for AuthTokens {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AuthTokens")
            .field("expires_at_unix", &self.expires_at_unix)
            .finish_non_exhaustive()
    }
}

impl AuthTokens {
    pub fn is_expiring_soon(&self) -> bool {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        now + EXPIRY_LEEWAY_SECS >= self.expires_at_unix
    }
}

struct PendingLogin {
    verifier: PkceCodeVerifier,
    state: CsrfToken,
    nonce: Nonce,
}

pub struct AuthClient {
    oidc_client: OidcClient,
    http_client: reqwest::Client,
    redirect_uri: Url,
}

impl AuthClient {
    pub async fn new(client_id: String, redirect_uri: String) -> Result<Self> {
        Compat::new(async move {
            let redirect_uri = Url::parse(&redirect_uri)?;

            if redirect_uri.scheme() != "http"
                || redirect_uri.host_str() != Some("127.0.0.1")
                || redirect_uri.path().is_empty()
                || redirect_uri.query().is_some()
                || redirect_uri.fragment().is_some()
            {
                bail!("Redirect URI must be an HTTP loopback URL on 127.0.0.1");
            }

            let _port = redirect_uri
                .port()
                .context("Redirect URI must specify a port")?;

            let http_client = reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(HTTP_TIMEOUT)
                .build()?;

            let metadata = CoreProviderMetadata::discover_async(
                IssuerUrl::new("https://auth.spacetimedb.com/oidc/".into())?,
                &http_client,
            )
            .await?;

            let oidc_client =
                CoreClient::from_provider_metadata(metadata, ClientId::new(client_id), None)
                    .set_redirect_uri(RedirectUrl::new(redirect_uri.to_string())?);

            Ok(Self {
                oidc_client,
                http_client,
                redirect_uri,
            })
        })
        .await
    }

    /// Opens the system browser, awaits the OAuth callback, and exchanges the PKCE code.
    /// Dropping this future immediately closes the loopback port!
    pub async fn login(&self) -> Result<AuthTokens> {
        Compat::new(async {
            let port = self.redirect_uri.port().context("Missing callback port")?;
            let listener = TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], port)))
                .await
                .context("Failed to bind OAuth callback port")?;

            let (auth_url, pending) = self.begin_login();
            open::that(&auth_url).context("Failed to open the system browser")?;

            let code = timeout(
                CALLBACK_TIMEOUT,
                self.accept_oauth_code(&listener, &pending.state),
            )
            .await
            .context("OAuth callback timed out")??;

            // Release the port immediately before doing the token exchange
            drop(listener);

            let token_response = self
                .oidc_client
                .exchange_code(AuthorizationCode::new(code))?
                .set_pkce_verifier(pending.verifier)
                .request_async(&self.http_client)
                .await?;

            let id_token = token_response.id_token().context("No ID token returned")?;
            let claims = id_token.claims(&self.oidc_client.id_token_verifier(), &pending.nonce)?;

            Ok(AuthTokens {
                id_token: id_token.to_string().into(),
                access_token: token_response.access_token().secret().clone().into(),
                refresh_token: token_response
                    .refresh_token()
                    .context("Refresh Token not found")?
                    .secret()
                    .clone()
                    .into(),
                expires_at_unix: claims.expiration().timestamp(),
            })
        })
        .await
    }

    /// Returns `tokens` immediately if still fresh, otherwise refreshes them.
    pub async fn ensure_fresh(&self, tokens: AuthTokens) -> Result<AuthTokens> {
        if !tokens.is_expiring_soon() {
            return Ok(tokens);
        }
        self.refresh(&tokens).await
    }

    pub async fn refresh(&self, current: &AuthTokens) -> Result<AuthTokens> {
        Compat::new(async {
            let token_response = self
                .oidc_client
                .exchange_refresh_token(&RefreshToken::new(current.refresh_token.to_string()))?
                .request_async(&self.http_client)
                .await?;

            let id_token = token_response
                .id_token()
                .context("No ID token returned on refresh")?;

            // Refreshed ID tokens do not carry the initial login nonce (OIDC Core §12.2).
            let claims = id_token.claims(
                &self.oidc_client.id_token_verifier(),
                |_: Option<&Nonce>| -> Result<(), String> { Ok(()) },
            )?;

            let refresh_token = token_response
                .refresh_token()
                .map(|t| t.secret().clone().into_boxed_str())
                .unwrap_or_else(|| current.refresh_token.clone());

            Ok(AuthTokens {
                id_token: id_token.to_string().into(),
                access_token: token_response.access_token().secret().clone().into(),
                refresh_token,
                expires_at_unix: claims.expiration().timestamp(),
            })
        })
        .await
    }

    fn begin_login(&self) -> (String, PendingLogin) {
        let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();

        let (auth_url, state, nonce) = self
            .oidc_client
            .authorize_url(
                CoreAuthenticationFlow::AuthorizationCode,
                CsrfToken::new_random,
                Nonce::new_random,
            )
            .add_scope(Scope::new("openid".to_owned()))
            .add_scope(Scope::new("profile".to_owned()))
            .add_scope(Scope::new("email".to_owned()))
            .add_scope(Scope::new("offline_access".to_owned()))
            .set_pkce_challenge(challenge)
            .url();

        (
            auth_url.to_string(),
            PendingLogin {
                verifier,
                state,
                nonce,
            },
        )
    }

    async fn accept_oauth_code(
        &self,
        listener: &TcpListener,
        expected_state: &CsrfToken,
    ) -> Result<String> {
        loop {
            let (mut stream, _) = listener.accept().await?;

            // Short read timeout so idle browser preconnect sockets don't stall the loop
            let Some((method, raw_target)) = read_request_line(&mut stream).await else {
                continue;
            };

            if method != "GET" {
                let _ = write_http_response(
                    &mut stream,
                    "405 Method Not Allowed",
                    "text/plain",
                    "Method not allowed",
                )
                .await;
                continue;
            }

            let Ok(callback_url) = Url::parse(&format!("http://127.0.0.1{raw_target}")) else {
                let _ = write_http_response(
                    &mut stream,
                    "400 Bad Request",
                    "text/plain",
                    "Bad request",
                )
                .await;
                continue;
            };

            if callback_url.path() != self.redirect_uri.path() {
                let _ =
                    write_http_response(&mut stream, "404 Not Found", "text/plain", "Not found")
                        .await;
                continue;
            }

            let params: Vec<_> = callback_url
                .query_pairs()
                .map(|(k, v)| (k.into_owned(), v.into_owned()))
                .collect();

            let state = exactly_one(&params, "state");
            if state.as_deref() != Some(expected_state.secret()) {
                let _ = write_http_response(
                    &mut stream,
                    "400 Bad Request",
                    "text/plain",
                    "Invalid OAuth state",
                )
                .await;
                continue;
            }

            if let Some((_, error)) = params.iter().find(|(k, _)| k == "error") {
                let description = params
                    .iter()
                    .find(|(k, _)| k == "error_description")
                    .map(|(_, v)| v.as_str())
                    .unwrap_or("No additional information");

                let _ = write_http_response(
                    &mut stream,
                    "400 Bad Request",
                    "text/plain",
                    "Authentication failed. You can close this window.",
                )
                .await;

                bail!("OAuth error: {error}: {description}");
            }

            let code =
                exactly_one(&params, "code").context("Missing or duplicate authorization code")?;

            let _ = write_http_response(
                &mut stream,
                "200 OK",
                "text/html; charset=utf-8",
                "<!doctype html><html><body>\
                 <h2>Authentication successful</h2>\
                 <p>You can close this window and return to the application.</p>\
                 </body></html>",
            )
            .await;

            return Ok(code);
        }
    }
}

async fn read_request_line(stream: &mut TcpStream) -> Option<(String, String)> {
    let mut buf = Vec::with_capacity(2048);
    let mut chunk = [0u8; 1024];

    let read_headers = async {
        while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
            if buf.len() >= 16 * 1024 {
                return None;
            }
            let n = stream.read(&mut chunk).await.ok()?;
            if n == 0 {
                return None;
            }
            buf.extend_from_slice(&chunk[..n]);
        }
        let line_end = buf.windows(2).position(|w| w == b"\r\n")?;
        let line = std::str::from_utf8(&buf[..line_end]).ok()?;
        let mut parts = line.split_whitespace();
        Some((parts.next()?.to_owned(), parts.next()?.to_owned()))
    };

    timeout(SOCKET_READ_TIMEOUT, read_headers)
        .await
        .ok()
        .flatten()
}

async fn write_http_response(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    body: &str,
) -> std::io::Result<()> {
    let response = format!(
        "HTTP/1.1 {status}\r\n\
         Content-Type: {content_type}\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\r\n\
         {body}",
        body.len()
    );
    stream.write_all(response.as_bytes()).await?;
    stream.shutdown().await
}

fn exactly_one(params: &[(String, String)], name: &str) -> Option<String> {
    let mut values = params.iter().filter(|(k, _)| k == name);
    let value = values.next()?.1.clone();
    if values.next().is_some() {
        return None;
    }
    Some(value)
}
