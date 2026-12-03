//! Reads the access tokens of the locally installed Claude Code and Codex CLIs.
//! The files are only read, never written or refreshed; tokens are never logged.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde_json::Value;

const CLAUDE_EXPIRED: &str =
    "Claude-Anmeldung abgelaufen. Claude Code einmal öffnen, dann wird das Token erneuert.";
pub const CODEX_EXPIRED: &str =
    "Codex-Anmeldung abgelaufen oder ungültig. Codex einmal öffnen bzw. \"codex login\" ausführen.";
/// Treat a token as expired a minute early so a session does not fail half way.
const EXPIRY_MARGIN_MS: u64 = 60_000;

#[derive(Debug, Serialize)]
pub struct RouteStatus {
    pub ok: bool,
    pub detail: String,
}

/// No Debug derive: the token must never end up in a log line.
pub struct ClaudeToken {
    pub access_token: String,
    pub expires_at_ms: u64,
    pub plan: Option<String>,
}

pub struct CodexAuth {
    pub access_token: String,
    pub account_id: Option<String>,
}

fn home() -> Result<PathBuf, String> {
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .ok_or_else(|| "Benutzerordner nicht gefunden".to_owned())
}

fn claude_credentials_path() -> Result<PathBuf, String> {
    match std::env::var_os("CLAUDE_CONFIG_DIR") {
        Some(dir) => Ok(PathBuf::from(dir).join(".credentials.json")),
        None => Ok(home()?.join(".claude").join(".credentials.json")),
    }
}

fn codex_auth_path() -> Result<PathBuf, String> {
    match std::env::var_os("CODEX_HOME") {
        Some(dir) => Ok(PathBuf::from(dir).join("auth.json")),
        None => Ok(home()?.join(".codex").join("auth.json")),
    }
}

fn read_json(path: &Path, missing: &str) -> Result<Value, String> {
    let text = std::fs::read_to_string(path).map_err(|_| missing.to_owned())?;
    serde_json::from_str(&text).map_err(|_| format!("{} ist nicht lesbar", path.display()))
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as u64)
        .unwrap_or(0)
}

fn parse_claude(json: &Value) -> Result<ClaudeToken, String> {
    let oauth = json
        .get("claudeAiOauth")
        .ok_or("Kein Claude.ai-Login gefunden (claude starten und /login ausführen)")?;
    let access_token = oauth
        .get("accessToken")
        .and_then(Value::as_str)
        .filter(|token| !token.is_empty())
        .ok_or("Claude-Token fehlt (claude starten und /login ausführen)")?
        .to_owned();
    let expires_at_ms = oauth
        .get("expiresAt")
        .and_then(|value| value.as_u64().or_else(|| value.as_f64().map(|f| f as u64)))
        .unwrap_or(0);
    let plan = oauth
        .get("subscriptionType")
        .and_then(Value::as_str)
        .map(str::to_owned);
    Ok(ClaudeToken {
        access_token,
        expires_at_ms,
        plan,
    })
}

fn parse_codex(json: &Value) -> Result<CodexAuth, String> {
    let tokens = json
        .get("tokens")
        .filter(|tokens| tokens.is_object())
        .ok_or("Codex ist nicht mit ChatGPT angemeldet (\"codex login\")")?;
    let access_token = tokens
        .get("access_token")
        .and_then(Value::as_str)
        .filter(|token| !token.is_empty())
        .ok_or("Codex-Token fehlt (\"codex login\")")?
        .to_owned();
    let account_id = tokens
        .get("account_id")
        .and_then(Value::as_str)
        .map(str::to_owned);
    Ok(CodexAuth {
        access_token,
        account_id,
    })
}

fn claude_token_info() -> Result<ClaudeToken, String> {
    let json = read_json(
        &claude_credentials_path()?,
        "Nicht bei Claude Code angemeldet (claude starten und /login ausführen)",
    )?;
    parse_claude(&json)
}

fn is_fresh(token: &ClaudeToken, now: u64) -> bool {
    token.expires_at_ms > now + EXPIRY_MARGIN_MS
}

/// Access token for the Claude voice stream, or a message for the user.
pub fn claude_token() -> Result<String, String> {
    let token = claude_token_info()?;
    if !is_fresh(&token, now_ms()) {
        return Err(CLAUDE_EXPIRED.to_owned());
    }
    Ok(token.access_token)
}

pub fn codex_auth() -> Result<CodexAuth, String> {
    let json = read_json(
        &codex_auth_path()?,
        "Nicht bei Codex angemeldet (\"codex login\")",
    )?;
    parse_codex(&json)
}

pub fn claude_status() -> RouteStatus {
    match claude_token_info() {
        Ok(token) if is_fresh(&token, now_ms()) => {
            let minutes = (token.expires_at_ms - now_ms()) / 60_000;
            let remaining = if minutes >= 120 {
                format!("{} h", minutes / 60)
            } else {
                format!("{minutes} min")
            };
            let plan = token
                .plan
                .map(|plan| format!(" ({plan})"))
                .unwrap_or_default();
            RouteStatus {
                ok: true,
                detail: format!("Angemeldet{plan} · Token noch {remaining} gültig"),
            }
        }
        Ok(_) => RouteStatus {
            ok: false,
            detail: CLAUDE_EXPIRED.to_owned(),
        },
        Err(detail) => RouteStatus { ok: false, detail },
    }
}

pub fn codex_status() -> RouteStatus {
    match codex_auth() {
        Ok(_) => RouteStatus {
            ok: true,
            detail: "Angemeldet über ChatGPT".to_owned(),
        },
        Err(detail) => RouteStatus { ok: false, detail },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_claude_credentials() {
        let token = parse_claude(&json!({"claudeAiOauth": {"accessToken": "abc", "expiresAt": 5_000_000u64, "subscriptionType": "max"}})).unwrap();
        assert_eq!(token.access_token, "abc");
        assert_eq!(token.expires_at_ms, 5_000_000);
        assert_eq!(token.plan.as_deref(), Some("max"));
        assert!(is_fresh(&token, 1_000_000));
        assert!(!is_fresh(&token, 4_990_000));
    }

    #[test]
    fn rejects_missing_claude_token() {
        assert!(parse_claude(&json!({"mcpOAuth": {}})).is_err());
        assert!(parse_claude(&json!({"claudeAiOauth": {"accessToken": ""}})).is_err());
    }

    #[test]
    fn parses_codex_chatgpt_login() {
        let auth =
            parse_codex(&json!({"tokens": {"access_token": "t", "account_id": "acc"}})).unwrap();
        assert_eq!(auth.access_token, "t");
        assert_eq!(auth.account_id.as_deref(), Some("acc"));
    }

    #[test]
    fn rejects_codex_api_key_only_login() {
        assert!(parse_codex(&json!({"OPENAI_API_KEY": "sk", "tokens": null})).is_err());
    }
}
