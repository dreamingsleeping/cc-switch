//! CodeBuddy / WorkBuddy 官方 TS SDK 网页登录：启动固定 SDK authenticate，
//! 将登录令牌保存到 Windows 凭据管理器，仅登记脱敏账号状态。
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::HashMap, path::{Path, PathBuf}, process::Stdio, sync::Arc, time::Duration};
use tauri::{Manager, State};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::{oneshot, watch, Mutex};
use tokio::time::{timeout, Instant};

use crate::qoder_gateway::QoderGateway;
use crate::commands::workbuddy_account::WorkBuddyAccountState;
use crate::services::workbuddy_account::{WorkBuddyAccount, WorkBuddyEdition};

const LOGIN_TIMEOUT: Duration = Duration::from_secs(330);
const CREDENTIAL_PREFIX: &str = "CCSwitch/CodeBuddySdk/v1/";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeBuddySdkAccount {
    pub id: String,
    pub region: String,
    pub user_id: String,
    #[serde(default)]
    pub user_name: String,
    #[serde(default)]
    pub user_nickname: String,
    pub authenticated_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enterprise_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enterprise: Option<String>,
    #[serde(default)]
    pub region_verified: bool,
    #[serde(default)]
    pub sdk_ready: bool,
    #[serde(default)]
    pub source: String,
}

#[derive(Debug, Default, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeBuddySdkLoginProgress {
    pub auth_url: Option<String>,
    pub complete: bool,
    pub error: Option<String>,
    pub account_id: Option<String>,
}

struct LoginFlow {
    cancel: oneshot::Sender<()>,
    progress: watch::Receiver<CodeBuddySdkLoginProgress>,
    task: tokio::task::JoinHandle<()>,
    expires_at: Instant,
}

#[derive(Default)]
pub struct CodeBuddySdkAuthState {
    flows: Mutex<HashMap<String, LoginFlow>>,
    accounts: Arc<Mutex<()>>,
}

fn valid_region(region: &str) -> bool {
    matches!(region, "cn" | "global")
}

fn valid_account_id(id: &str) -> bool {
    let Some(rest) = id.strip_prefix("cb-") else { return false; };
    let Some((region, hex)) = rest.split_once('-') else { return false; };
    valid_region(region)
        && hex.len() == 32
        && hex.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn account_id_for(region: &str, user_id: &str) -> Result<String, String> {
    if !valid_region(region) {
        return Err("CodeBuddy 地区无效".into());
    }
    let user_id = user_id.trim();
    if user_id.is_empty() || user_id.chars().count() > 256 || user_id.chars().any(|c| c.is_control()) {
        return Err("CodeBuddy 账号身份无效".into());
    }
    let digest = Sha256::digest(user_id.as_bytes());
    let hex: String = digest.iter().take(16).map(|byte| format!("{byte:02x}")).collect();
    Ok(format!("cb-{region}-{hex}"))
}

fn safe_text(value: Option<&serde_json::Value>, limit: usize) -> Option<String> {
    let text = value?.as_str()?.trim();
    if text.is_empty() || text.chars().count() > limit || text.chars().any(|c| c.is_control()) {
        return None;
    }
    Some(text.to_string())
}

fn accounts_dir(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let base = app
        .path()
        .app_local_data_dir()
        .map_err(|_| "无法定位 CodeBuddy 账号目录")?;
    Ok(base.join("qoder-gateway").join("codebuddy-accounts"))
}

fn read_accounts(dir: &Path) -> Result<Vec<CodeBuddySdkAccount>, String> {
    let mut accounts = Vec::new();
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(accounts),
        Err(error) => return Err(format!("无法读取 CodeBuddy 账号目录: {error}")),
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue; };
        if !valid_account_id(name) || !entry.path().is_file() {
            continue;
        }
        let text = match std::fs::read_to_string(entry.path()) {
            Ok(text) => text,
            Err(_) => continue,
        };
        let Ok(mut account) = serde_json::from_str::<CodeBuddySdkAccount>(&text) else { continue; };
        if account.id != name || account_id_for(&account.region, &account.user_id).as_deref() != Ok(name) {
            continue;
        }
        account.sdk_ready = account.region_verified;
        account.source = "sdk".into();
        accounts.push(account);
    }
    accounts.sort_by(|a, b| b.authenticated_at.cmp(&a.authenticated_at).then_with(|| a.id.cmp(&b.id)));
    Ok(accounts)
}

fn write_account(dir: &Path, account: &CodeBuddySdkAccount) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|error| format!("无法创建 CodeBuddy 账号目录: {error}"))?;
    let target = dir.join(&account.id);
    let temp = dir.join(format!(".{}.tmp", account.id));
    let body = serde_json::to_string(account).map_err(|_| "CodeBuddy 账号登记失败".to_string())?;
    std::fs::write(&temp, body).map_err(|error| format!("无法登记 CodeBuddy 账号: {error}"))?;
    std::fs::rename(&temp, &target).map_err(|error| format!("无法保存 CodeBuddy 账号: {error}"))?;
    Ok(())
}

#[cfg(target_os = "windows")]
fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(target_os = "windows")]
fn save_token(account_id: &str, token: &str) -> Result<(), String> {
    use windows_sys::Win32::Security::Credentials::{
        CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC,
    };
    let target_text = format!("{CREDENTIAL_PREFIX}{account_id}");
    let mut target = wide(&target_text);
    let mut comment = wide("CodeBuddy SDK token; encoding=utf-8");
    let mut user = wide("CCSwitch");
    let mut blob = token.as_bytes().to_vec();
    if blob.len() > 2560 {
        blob.fill(0);
        return Err("CodeBuddy SDK 令牌超过 Windows 凭据存储上限，未覆盖旧凭据".into());
    }
    let mut credential = CREDENTIALW::default();
    credential.Type = CRED_TYPE_GENERIC;
    credential.TargetName = target.as_mut_ptr();
    credential.Comment = comment.as_mut_ptr();
    credential.CredentialBlobSize = blob.len() as u32;
    credential.CredentialBlob = blob.as_mut_ptr();
    credential.Persist = CRED_PERSIST_LOCAL_MACHINE;
    credential.UserName = user.as_mut_ptr();
    let saved = unsafe { CredWriteW(&credential, 0) };
    let code = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
    blob.fill(0);
    if saved == 0 {
        return Err(format!("CodeBuddy SDK 凭据保存失败（{code}）"));
    }
    Ok(())
}

#[cfg(not(target_os = "windows"))]
fn save_token(_account_id: &str, _token: &str) -> Result<(), String> {
    Err("CodeBuddy SDK 凭据保存当前仅支持 Windows 凭据管理器".into())
}

#[cfg(target_os = "windows")]
fn delete_token(account_id: &str) -> Result<(), String> {
    use windows_sys::Win32::Security::Credentials::{CredDeleteW, CRED_TYPE_GENERIC};
    let target_text = format!("{CREDENTIAL_PREFIX}{account_id}");
    let mut target = wide(&target_text);
    if unsafe { CredDeleteW(target.as_mut_ptr(), CRED_TYPE_GENERIC, 0) } == 0 {
        let code = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
        if code != 1168 {
            return Err(format!("CodeBuddy SDK 凭据删除失败（{code}）"));
        }
    }
    Ok(())
}

#[cfg(not(target_os = "windows"))]
fn delete_token(_account_id: &str) -> Result<(), String> {
    Ok(())
}

fn login_error_message(error_type: &str, code: Option<&str>) -> String {
    if code == Some("CODEBUDDY_AUTH_INTERACTIVE_REQUIRED") {
        return "登录组件返回了旧登录态，尚未完成所选地区的网页授权，请重新登录".into();
    }
    match error_type {
        "initialization_timeout" => "官方登录组件初始化超时，尚未取得授权地址；请检查所选地区网络后重试".into(),
        "timeout" => "CodeBuddy 登录超时，请重试".into(),
        "cancelled" => "CodeBuddy 登录已取消".into(),
        "network_error" => "CodeBuddy 登录网络失败，请检查网络后重试".into(),
        "invalid_method" => "CodeBuddy 登录方式无效".into(),
        "auth_failed" => "CodeBuddy 官方登录未完成，请重试".into(),
        _ => match code.filter(|value| value.starts_with("CODEBUDDY_") && value.len() <= 80) {
            Some(code) => format!("CodeBuddy 登录启动失败（{code}）"),
            None => "CodeBuddy 登录启动失败".into(),
        },
    }
}

async fn stop_login_child(child: &mut tokio::process::Child) {
    #[cfg(target_os = "windows")]
    if let Some(pid) = child.id() {
        let mut kill = Command::new("taskkill");
        kill.args(["/PID", &pid.to_string(), "/T", "/F"])
            .creation_flags(0x08000000).stdout(Stdio::null()).stderr(Stdio::null());
        let _ = timeout(Duration::from_secs(5), kill.status()).await;
    }
    let _ = child.kill().await;
    let _ = child.wait().await;
}

async fn run_login(
    app: tauri::AppHandle,
    region: String,
    flow_id: String,
    root: PathBuf,
    node: PathBuf,
    script: PathBuf,
    profile: PathBuf,
    cancel: oneshot::Receiver<()>,
    progress: &watch::Sender<CodeBuddySdkLoginProgress>,
    accounts: Arc<Mutex<()>>,
) -> Result<(), String> {
    let mut command = Command::new(&node);
    let (sdk_snapshot, _) = crate::sdk_official::snapshot(&app, &crate::sdk_runtime::runtime_components(&root)?)?;
    command
        .arg(&script)
        .arg("--region")
        .arg(&region)
        .arg("--profile")
        .arg(&profile)
        .current_dir(&root)
        .env("CCSWITCH_OFFICIAL_SDK_STATE", sdk_snapshot)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(target_os = "windows")]
    {
        command.creation_flags(0x0800_0000);
    }
    let mut child = command.spawn().map_err(|error| format!("CodeBuddy 登录进程启动失败: {error}"))?;
    let _stdin = child.stdin.take();
    let stderr = child.stderr.take();
    if let Some(mut stderr) = stderr {
        tokio::spawn(async move {
            let _ = tokio::io::copy(&mut stderr, &mut tokio::io::sink()).await;
        });
    }
    let stdout = child.stdout.take().ok_or_else(|| "CodeBuddy 登录输出缺失".to_string())?;
    let mut lines = BufReader::new(stdout).lines();
    let mut cancel = cancel;
    let deadline = tokio::time::sleep(LOGIN_TIMEOUT);
    tokio::pin!(deadline);
    let mut total = 0usize;
    let mut reading = true;
    let outcome = loop {
        tokio::select! {
            _ = &mut cancel => {
                stop_login_child(&mut child).await;
                break Err("CodeBuddy 登录已取消".to_string());
            }
            _ = &mut deadline => {
                stop_login_child(&mut child).await;
                break Err("CodeBuddy 登录超时，请重试".to_string());
            }
            line = lines.next_line(), if reading => {
                match line {
                    Ok(Some(line)) => {
                        total += line.len();
                        if total > 96 * 1024 {
                            stop_login_child(&mut child).await;
                            break Err("CodeBuddy 登录输出异常".to_string());
                        }
                        let Ok(event) = serde_json::from_str::<serde_json::Value>(&line) else { continue; };
                        match event.get("type").and_then(|v| v.as_str()) {
                            Some("auth_url") => {
                                let Some(url) = event.get("url").and_then(|v| v.as_str()) else { continue; };
                                let url = url.trim();
                                if !url.starts_with("https://") || url.len() > 4096 || url.chars().any(|c| c.is_control()) {
                                    continue;
                                }
                                progress.send_modify(|value| value.auth_url = Some(url.to_string()));
                            }
                            Some("account") => {
                                let account_payload = event.get("account").cloned().unwrap_or(serde_json::Value::Null);
                                let token = event.get("token").and_then(|v| v.as_str()).unwrap_or("");
                                if token.len() < 8 || token.len() > 8192 || token.chars().any(|c| c.is_control() || c.is_whitespace()) {
                                    break Err("CodeBuddy 登录返回的凭据格式无效".to_string());
                                }
                                let payload_region = account_payload.get("region").and_then(|v| v.as_str()).unwrap_or("");
                                let payload_provider = account_payload.get("provider").and_then(|v| v.as_str()).unwrap_or("");
                                if payload_region != region || payload_provider != "codebuddy_sdk" {
                                    break Err("CodeBuddy 登录账号与所选地区不一致".to_string());
                                }
                                let Some(user_id) = account_payload.get("userId").and_then(|v| v.as_str()) else {
                                    break Err("CodeBuddy 登录账号身份缺失".to_string());
                                };
                                let account_id = match account_id_for(&region, user_id) {
                                    Ok(id) => id,
                                    Err(error) => break Err(error),
                                };
                                let account = CodeBuddySdkAccount {
                                    id: account_id.clone(),
                                    region: region.clone(),
                                    user_id: user_id.trim().to_string(),
                                    user_name: safe_text(account_payload.get("userName"), 128).unwrap_or_default(),
                                    user_nickname: safe_text(account_payload.get("userNickname"), 128).unwrap_or_default(),
                                    authenticated_at: chrono::Utc::now().timestamp(),
                                    enterprise_id: safe_text(account_payload.get("enterpriseId"), 128),
                                    enterprise: safe_text(account_payload.get("enterprise"), 256),
                                    region_verified: true,
                                    sdk_ready: true,
                                    source: "sdk".into(),
                                };
                                let _guard = accounts.lock().await;
                                if let Err(error) = save_token(&account_id, token) {
                                    break Err(error);
                                }
                                let dir = match accounts_dir(&app) {
                                    Ok(dir) => dir,
                                    Err(error) => break Err(error),
                                };
                                if let Err(error) = write_account(&dir, &account) {
                                    break Err(format!("凭据已保存，但账号登记未完成，请重新登录完成登记：{error}"));
                                }
                                progress.send_modify(|value| {
                                    value.complete = true;
                                    value.account_id = Some(account_id.clone());
                                    value.error = None;
                                });
                                let _ = timeout(Duration::from_secs(5), child.wait()).await;
                                break Ok(());
                            }
                            Some("error") => {
                                let error_type = event.get("error_type").and_then(|v| v.as_str()).unwrap_or("auth_failed");
                                let code = event.get("code").and_then(|v| v.as_str());
                                break Err(login_error_message(error_type, code));
                            }
                            _ => continue,
                        }
                    }
                    Ok(None) => reading = false,
                    Err(_) => break Err("无法读取 CodeBuddy 登录输出".to_string()),
                }
            }
            status = child.wait(), if !reading => {
                break match status {
                    Ok(status) if status.success() => Err("CodeBuddy 登录未返回账号".to_string()),
                    _ => Err("CodeBuddy 登录进程异常退出".to_string()),
                };
            }
        }
    };
    stop_login_child(&mut child).await;
    let _ = flow_id;
    let _ = std::fs::remove_dir_all(&profile);
    outcome
}

#[tauri::command]
pub async fn codebuddy_sdk_start_login(
    app: tauri::AppHandle,
    region: String,
    state: State<'_, CodeBuddySdkAuthState>,
    gateway: State<'_, QoderGateway>,
) -> Result<String, String> {
    if !valid_region(&region) {
        return Err("CodeBuddy 地区无效".into());
    }
    let root = gateway.sidecar_root().await?;
    let runner = root.join("runtime/node-tools/node_modules/node/bin/node.exe");
    let script = root.join("scripts/codebuddy_sdk_login.mjs");
    if !runner.is_file() || !script.is_file() {
        return Err("未找到随附的 CodeBuddy SDK 登录组件".into());
    }
    let flow_id = uuid::Uuid::new_v4().simple().to_string();
    let profile = std::env::temp_dir().join(format!("cc-switch-codebuddy-login-{flow_id}"));
    std::fs::create_dir_all(&profile).map_err(|_| "无法创建 CodeBuddy 登录临时目录".to_string())?;
    let (progress_tx, progress_rx) = watch::channel(CodeBuddySdkLoginProgress::default());
    let (cancel_tx, cancel_rx) = oneshot::channel();
    let accounts = state.accounts.clone();
    let task_flow_id = flow_id.clone();
    let task = tokio::spawn(async move {
        let result = run_login(
            app,
            region,
            task_flow_id,
            root,
            runner,
            script,
            profile,
            cancel_rx,
            &progress_tx,
            accounts,
        )
        .await;
        if let Err(message) = result {
            progress_tx.send_modify(|value| {
                value.complete = false;
                value.error = Some(message);
            });
        }
    });
    let mut flows = state.flows.lock().await;
    flows.insert(
        flow_id.clone(),
        LoginFlow {
            cancel: cancel_tx,
            progress: progress_rx,
            task,
            expires_at: Instant::now() + Duration::from_secs(420),
        },
    );
    Ok(flow_id)
}

#[tauri::command]
pub async fn codebuddy_sdk_poll_login(
    flow_id: String,
    state: State<'_, CodeBuddySdkAuthState>,
) -> Result<CodeBuddySdkLoginProgress, String> {
    let mut flows = state.flows.lock().await;
    let Some(flow) = flows.get(&flow_id) else {
        return Err("CodeBuddy 登录流程不存在或已过期".into());
    };
    let value = flow.progress.borrow().clone();
    let finished = value.complete || value.error.is_some() || flow.expires_at <= Instant::now();
    if finished {
        if let Some(flow) = flows.remove(&flow_id) {
            if !value.complete && value.error.is_none() {
                let _ = flow.cancel.send(());
                let _ = flow.task.await;
                return Err("CodeBuddy 登录流程已过期".into());
            }
        }
    }
    Ok(value)
}

#[tauri::command]
pub async fn codebuddy_sdk_cancel_login(
    flow_id: String,
    state: State<'_, CodeBuddySdkAuthState>,
) -> Result<(), String> {
    if let Some(flow) = state.flows.lock().await.remove(&flow_id) {
        let _ = flow.cancel.send(());
        let _ = flow.task.await;
    }
    Ok(())
}

fn merge_workbuddy_accounts(accounts: &mut Vec<CodeBuddySdkAccount>, workbuddy: Vec<WorkBuddyAccount>) -> Result<(), String> {
    for account in workbuddy {
        let region = account.edition.as_str();
        let user_id = if account.edition == WorkBuddyEdition::Global {
            account.id.strip_prefix("ai:").unwrap_or(&account.id)
        } else { &account.id };
        let id = account_id_for(region, user_id)?;
        if let Some(existing) = accounts.iter_mut().find(|item| item.id == id) {
            if !existing.region_verified {
                existing.source = "workbuddy".into();
                existing.user_nickname = account.label();
            }
            continue;
        }
        accounts.push(CodeBuddySdkAccount {
            id, region: region.into(), user_id: user_id.into(), user_name: String::new(),
            user_nickname: account.label(), authenticated_at: account.captured_at,
            enterprise_id: None, enterprise: None, region_verified: false, sdk_ready: false,
            source: "workbuddy".into(),
        });
    }
    Ok(())
}

#[tauri::command]
pub fn codebuddy_sdk_list_accounts(app: tauri::AppHandle, workbuddy: State<'_, WorkBuddyAccountState>) -> Result<Vec<CodeBuddySdkAccount>, String> {
    let dir = accounts_dir(&app)?;
    let mut accounts = read_accounts(&dir)?;
    for edition in WorkBuddyEdition::ALL {
        merge_workbuddy_accounts(&mut accounts, workbuddy.0.list_for(edition))?;
    }
    Ok(accounts)
}

#[tauri::command]
pub async fn codebuddy_sdk_remove_account(
    app: tauri::AppHandle,
    account_id: String,
    state: State<'_, CodeBuddySdkAuthState>,
) -> Result<Vec<CodeBuddySdkAccount>, String> {
    if !valid_account_id(&account_id) {
        return Err("CodeBuddy 账号标识无效".into());
    }
    let _guard = state.accounts.lock().await;
    delete_token(&account_id)?;
    let dir = accounts_dir(&app)?;
    let target = dir.join(&account_id);
    if target.exists() {
        std::fs::remove_file(&target).map_err(|error| format!("无法移除 CodeBuddy 账号: {error}"))?;
    }
    read_accounts(&dir)
}

#[cfg(test)]
mod tests {
    use super::{account_id_for, login_error_message, valid_account_id, valid_region};

    #[cfg(target_os = "windows")]
    #[test]
    fn codebuddy_sdk_utf8_vault_roundtrip_and_size_failure_preserve_existing() {
        use windows_sys::Win32::Security::Credentials::{CredReadW, CredFree, CREDENTIALW, CRED_TYPE_GENERIC};
        let account = account_id_for("cn", &format!("isolated-test-{}", uuid::Uuid::new_v4())).unwrap();
        let secret = "fixture-only-".repeat(140);
        super::save_token(&account, &secret).unwrap();
        let result = std::panic::catch_unwind(|| {
            assert!(super::save_token(&account, &"x".repeat(2561)).is_err());
            let target = super::wide(&format!("{}{}", super::CREDENTIAL_PREFIX, account));
            let mut pointer: *mut CREDENTIALW = std::ptr::null_mut();
            assert_ne!(unsafe { CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut pointer) }, 0);
            let bytes = unsafe { std::slice::from_raw_parts((*pointer).CredentialBlob, (*pointer).CredentialBlobSize as usize).to_vec() };
            unsafe { CredFree(pointer.cast()) };
            assert_eq!(bytes, secret.as_bytes());
        });
        super::delete_token(&account).unwrap();
        result.unwrap();
    }

    #[test]
    fn codebuddy_sdk_account_id_is_stable_and_region_scoped() {
        let cn = account_id_for("cn", "user-1").unwrap();
        assert_eq!(cn, account_id_for("cn", "user-1").unwrap());
        assert!(valid_account_id(&cn));
        assert!(cn.starts_with("cb-cn-"));
        let global = account_id_for("global", "user-1").unwrap();
        assert!(global.starts_with("cb-global-"));
        assert_ne!(cn, global);
        assert!(account_id_for("other", "user-1").is_err());
        assert!(account_id_for("cn", " ").is_err());
        assert!(!valid_account_id("cb-cn-short"));
        assert!(!valid_account_id("cb-cn-ABCDEF0123456789abcdef0123456789"));
    }

    #[test]
    fn codebuddy_sdk_errors_are_fixed_messages() {
        assert!(login_error_message("initialization_timeout", None).contains("尚未取得授权地址"));
        assert!(login_error_message("auth_failed", Some("CODEBUDDY_AUTH_INTERACTIVE_REQUIRED")).contains("旧登录态"));
        assert!(login_error_message("cancelled", None).contains("取消"));
        assert!(login_error_message("timeout", None).contains("超时"));
        assert!(login_error_message("start_failed", Some("CODEBUDDY_SDK_SOURCE_CHANGED")).contains("CODEBUDDY_SDK_SOURCE_CHANGED"));
        assert!(!login_error_message("start_failed", Some("secret=abc")).contains("secret"));
        assert!(valid_region("cn") && valid_region("global") && !valid_region("cn-b"));
    }

    #[test]
    fn workbuddy_collected_accounts_ignore_provider_added_state_and_keep_regions() {
        use super::*;
        let fixture = |edition, id: &str| WorkBuddyAccount {
            id: id.into(), edition, kind: None, nickname: Some("fixture".into()), plan: None,
            expires_at: None, refresh_expires_at: None, added_at: 1, captured_at: 2, expired: false,
        };
        let mut accounts = Vec::new();
        merge_workbuddy_accounts(&mut accounts, vec![fixture(WorkBuddyEdition::Cn,"u1"),fixture(WorkBuddyEdition::Cn,"u2"),fixture(WorkBuddyEdition::Global,"ai:u1")]).unwrap();
        assert_eq!(accounts.len(), 3);
        assert_eq!(accounts.iter().filter(|a| a.region == "cn").count(), 2);
        assert_eq!(accounts.iter().filter(|a| a.region == "global").count(), 1);
        assert!(accounts.iter().all(|a| !a.sdk_ready && a.source == "workbuddy"));
        let id = account_id_for("global","u1").unwrap();
        let global = accounts.iter_mut().find(|a| a.id == id).unwrap();
        global.region_verified = true; global.sdk_ready = true; global.source = "sdk".into();
        merge_workbuddy_accounts(&mut accounts, vec![fixture(WorkBuddyEdition::Global,"ai:u1")]).unwrap();
        assert_eq!(accounts.len(), 3);
        assert!(accounts.iter().find(|a| a.id == id).unwrap().sdk_ready);
    }
}
