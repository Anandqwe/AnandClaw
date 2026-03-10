use anyhow::Context;
use rand::Rng;
use sha2::{Digest, Sha256};
use tracing::info;

/// Tokens returned from a successful OAuth PKCE flow.
pub struct OAuthTokens {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expires_at: Option<i64>,
    pub account_id: Option<String>,
}

/// Perform the full OAuth PKCE flow for OpenAI Codex.
///
/// 1. Generate PKCE verifier + challenge + random state
/// 2. Open browser to authorization URL
/// 3. Listen on localhost:1455 for the callback
/// 4. Exchange the code for tokens
pub async fn perform_oauth_flow() -> anyhow::Result<OAuthTokens> {
    let (verifier, challenge) = generate_pkce();
    let state = generate_state();

    let auth_url = format!(
        "https://auth.openai.com/oauth/authorize?\
         client_id=codex-cli&\
         response_type=code&\
         redirect_uri=http%3A%2F%2F127.0.0.1%3A1455%2Fauth%2Fcallback&\
         scope=openid%20profile%20email%20offline_access&\
         state={}&\
         code_challenge={}&\
         code_challenge_method=S256",
        state, challenge
    );

    info!("Opening browser for OpenAI Codex authentication...");
    info!("If the browser does not open, visit: {}", auth_url);

    // Try to open browser
    let _ = open_browser(&auth_url);

    // Listen for the callback
    let code = listen_for_callback(&state).await?;

    // Exchange code for tokens
    let tokens = exchange_code(&code, &verifier).await?;

    Ok(tokens)
}

/// Generate PKCE code verifier and challenge.
fn generate_pkce() -> (String, String) {
    let mut rng = rand::thread_rng();
    let verifier: String = (0..128)
        .map(|_| {
            let idx = rng.gen_range(0..62);
            let c = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789"[idx];
            c as char
        })
        .collect();

    let mut hasher = Sha256::new();
    hasher.update(verifier.as_bytes());
    let hash = hasher.finalize();
    let challenge = base64::Engine::encode(&base64::engine::general_purpose::URL_SAFE_NO_PAD, hash);

    (verifier, challenge)
}

fn generate_state() -> String {
    let mut rng = rand::thread_rng();
    (0..32)
        .map(|_| {
            let idx = rng.gen_range(0..16);
            "0123456789abcdef".as_bytes()[idx] as char
        })
        .collect()
}

/// Open the user's default browser.
fn open_browser(url: &str) -> anyhow::Result<()> {
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open").arg(url).spawn()?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open").arg(url).spawn()?;
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("cmd")
            .args(["/c", "start", url])
            .spawn()?;
    }
    Ok(())
}

/// Start a local server on port 1455 and wait for the OAuth callback.
async fn listen_for_callback(expected_state: &str) -> anyhow::Result<String> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:1455").await?;
    info!("Listening on http://127.0.0.1:1455/auth/callback for OAuth callback...");

    let (mut stream, _addr) = listener.accept().await?;
    let mut buf = vec![0u8; 4096];
    let n = stream.read(&mut buf).await?;
    let request = String::from_utf8_lossy(&buf[..n]);

    // Parse the GET request for the code and state parameters
    let first_line = request.lines().next().unwrap_or("");
    let path = first_line.split_whitespace().nth(1).unwrap_or("");
    let query = path.split('?').nth(1).unwrap_or("");

    let mut code = None;
    let mut state = None;

    for param in query.split('&') {
        let mut kv = param.splitn(2, '=');
        match (kv.next(), kv.next()) {
            (Some("code"), Some(v)) => code = Some(v.to_string()),
            (Some("state"), Some(v)) => state = Some(v.to_string()),
            _ => {}
        }
    }

    // Send success response before validating
    let response = "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\n\r\n\
        <html><body><h1>Authentication successful!</h1>\
        <p>You can close this window and return to AnandClaw.</p></body></html>";
    stream.write_all(response.as_bytes()).await?;
    stream.shutdown().await?;

    // Validate state
    let received_state = state.context("No state in callback")?;
    if received_state != expected_state {
        anyhow::bail!("OAuth state mismatch");
    }

    code.context("No code in callback")
}

/// Exchange the authorization code for access and refresh tokens.
async fn exchange_code(code: &str, verifier: &str) -> anyhow::Result<OAuthTokens> {
    let client = crate::common::build_http_client()?;

    let response = client
        .post("https://auth.openai.com/oauth/token")
        .form(&[
            ("grant_type", "authorization_code"),
            ("client_id", "codex-cli"),
            ("code", code),
            ("redirect_uri", "http://127.0.0.1:1455/auth/callback"),
            ("code_verifier", verifier),
        ])
        .send()
        .await?;

    let status = response.status();
    if !status.is_success() {
        let error_text = response.text().await.unwrap_or_default();
        anyhow::bail!("Token exchange failed ({}): {}", status, error_text);
    }

    let body: serde_json::Value = response.json().await?;

    let access_token = body
        .get("access_token")
        .and_then(|v| v.as_str())
        .context("No access_token in response")?
        .to_string();

    let refresh_token = body
        .get("refresh_token")
        .and_then(|v| v.as_str())
        .map(String::from);

    let expires_in = body.get("expires_in").and_then(|v| v.as_i64());

    let expires_at = expires_in.map(|ei| chrono::Utc::now().timestamp_millis() + ei * 1000);

    // Extract account_id from the JWT access token (if present)
    let account_id = extract_account_id(&access_token);

    Ok(OAuthTokens {
        access_token,
        refresh_token,
        expires_at,
        account_id,
    })
}

/// Extract accountId from the JWT payload (without verification — we're the issuer's client).
fn extract_account_id(token: &str) -> Option<String> {
    let parts: Vec<&str> = token.split('.').collect();
    if parts.len() != 3 {
        return None;
    }
    let payload =
        base64::Engine::decode(&base64::engine::general_purpose::URL_SAFE_NO_PAD, parts[1]).ok()?;
    let json: serde_json::Value = serde_json::from_slice(&payload).ok()?;
    json.get("https://api.openai.com/auth")
        .and_then(|auth| auth.get("account_id"))
        .and_then(|id| id.as_str())
        .map(String::from)
}

/// Refresh an expired access token.
pub async fn refresh_token(refresh: &str) -> anyhow::Result<OAuthTokens> {
    let client = crate::common::build_http_client()?;

    let response = client
        .post("https://auth.openai.com/oauth/token")
        .form(&[
            ("grant_type", "refresh_token"),
            ("client_id", "codex-cli"),
            ("refresh_token", refresh),
        ])
        .send()
        .await?;

    let status = response.status();
    if !status.is_success() {
        let error_text = response.text().await.unwrap_or_default();
        anyhow::bail!("Token refresh failed ({}): {}", status, error_text);
    }

    let body: serde_json::Value = response.json().await?;

    let access_token = body
        .get("access_token")
        .and_then(|v| v.as_str())
        .context("No access_token in refresh response")?
        .to_string();

    let new_refresh = body
        .get("refresh_token")
        .and_then(|v| v.as_str())
        .map(String::from);

    let expires_in = body.get("expires_in").and_then(|v| v.as_i64());
    let expires_at = expires_in.map(|ei| chrono::Utc::now().timestamp_millis() + ei * 1000);
    let account_id = extract_account_id(&access_token);

    Ok(OAuthTokens {
        access_token,
        refresh_token: new_refresh.or_else(|| Some(refresh.to_string())),
        expires_at,
        account_id,
    })
}
