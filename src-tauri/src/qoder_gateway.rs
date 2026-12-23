//! Managed Qoder SDK Gateway sidecar for the custom CC Switch build.

use serde::Serialize;
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Manager, State};

#[cfg(target_os = "windows")]
#[path = "qoder_gateway_accounts.rs"]
mod account_storage;

const DEFAULT_PORT: u16 = 8090;
const START_ARGS: [&str; 1] = ["-DesktopAccounts"];
const STOP_WAIT: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QoderGatewayStatus {
    pub phase: String,
    pub message: String,
    pub pid: Option<u32>,
    pub port: u16,
    pub launcher_available: bool,
    pub last_error: Option<String>,
}

impl Default for QoderGatewayStatus {
    fn default() -> Self {
        Self {
            phase: "stopped".into(),
            message: "已停止".into(),
            pid: None,
            port: DEFAULT_PORT,
            launcher_available: false,
            last_error: None,
        }
    }
}

#[derive(Default)]
struct GatewayInner {
    child: Option<Box<dyn process_wrap::tokio::ChildWrapper>>,
    pid: Option<u32>,
    loaded_root: Option<PathBuf>,
    loaded_components: Option<Vec<crate::sdk_runtime::Component>>,
}

#[derive(Clone)]
pub struct QoderGateway {
    app: AppHandle,
    inner: Arc<tokio::sync::Mutex<GatewayInner>>,
    status: Arc<Mutex<QoderGatewayStatus>>,
}

impl QoderGateway {
    pub fn new(app: AppHandle) -> Self {
        Self {
            app,
            inner: Arc::new(tokio::sync::Mutex::new(GatewayInner::default())),
            status: Arc::new(Mutex::new(QoderGatewayStatus::default())),
        }
    }

    fn resolve_launcher(&self) -> Option<PathBuf> {
        if let Some(root) = std::env::var_os("CCSWITCH_QODER_SIDECAR_ROOT") {
            let candidate = PathBuf::from(root).join("scripts/start_qoder_sdk_gateway.ps1");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        // Only debug builds may run from the workspace; release installs use the bundled archive.
        #[cfg(debug_assertions)]
        {
            let candidate = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../../scripts/start_qoder_sdk_gateway.ps1");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        None
    }

    fn archive_path(&self) -> Option<PathBuf> {
        let resource_dir = self.app.path().resource_dir().ok()?;
        let candidate = resource_dir.join("qoder-sidecar.zip");
        candidate.is_file().then_some(candidate)
    }

    fn launcher_available(&self) -> bool {
        self.resolve_launcher().is_some() || self.archive_path().is_some()
    }

    async fn prepare_bundled_launcher(&self) -> Result<PathBuf, String> {
        if let Some(launcher) = self.resolve_launcher() {
            return Ok(launcher);
        }
        let Some(archive) = self.archive_path() else {
            return Err("QODER_SDK_GATEWAY_LAUNCHER_MISSING".into());
        };
        let state_root = self
            .app
            .path()
            .app_local_data_dir()
            .map(|dir| dir.join("qoder-gateway"))
            .unwrap_or_else(|_| std::env::temp_dir().join("cc-switch-qoder-gateway"));
        tokio::task::spawn_blocking(move || {
            let root = prepare_bundled_runtime(&archive, &state_root)?;
            let launcher = launcher_in_root(&root);
            launcher
                .is_file()
                .then_some(launcher)
                .ok_or_else(|| "QODER_SDK_GATEWAY_EXTRACT_INVALID".into())
        })
        .await
        .map_err(|error| format!("QODER_SDK_GATEWAY_EXTRACT_TASK_FAILED: {error}"))?
    }

    pub async fn sidecar_root(&self) -> Result<PathBuf, String> {
        let launcher = self.prepare_launcher().await?;
        launcher
            .parent()
            .and_then(|scripts| scripts.parent())
            .map(|root| root.to_path_buf())
            .ok_or_else(|| "CODEBUDDY_SDK_SIDECAR_ROOT_INVALID".to_string())
    }

    async fn prepare_launcher(&self) -> Result<PathBuf, String> {
        let bundled = self.prepare_bundled_launcher().await?;
        let root = bundled.parent().and_then(|p| p.parent()).ok_or("SDK 组件目录无效")?;
        let selected = crate::sdk_runtime::selected_root(&self.app, root)?;
        let launcher = launcher_in_root(&selected);
        if !launcher.is_file() { return Err("SDK 更新包缺少网关启动入口".into()); }
        Ok(launcher)
    }

    pub async fn loaded_sidecar_root(&self) -> Option<PathBuf> {
        self.inner.lock().await.loaded_root.clone()
    }

    pub async fn loaded_sdk_components(&self) -> Option<Vec<crate::sdk_runtime::Component>> {
        self.inner.lock().await.loaded_components.clone()
    }

    fn set_status(&self, status: QoderGatewayStatus) {
        if let Ok(mut current) = self.status.lock() {
            *current = status;
        }
    }

    fn snapshot(&self) -> QoderGatewayStatus {
        let mut status = self.status.lock().map(|s| s.clone()).unwrap_or_default();
        status.launcher_available = self.launcher_available();
        status
    }

    pub async fn status(&self) -> QoderGatewayStatus {
        let exit = {
            let mut inner = self.inner.lock().await;
            let exit = match inner.child.as_mut() {
                Some(child) => child.try_wait().ok().flatten(),
                None => None,
            };
            if exit.is_some() {
                inner.child = None;
                inner.pid = None;
                inner.loaded_root = None;
                inner.loaded_components = None;
            }
            exit
        };
        if let Some(exit) = exit {
            log::warn!("[QoderGateway] 子进程已退出: {exit}");
            if let Ok(mut status) = self.status.lock() {
                status.pid = None;
                if exit.success() {
                    status.phase = "stopped".into();
                    status.message = "已停止".into();
                } else {
                    status.phase = "failed".into();
                    status.message = status
                        .last_error
                        .as_deref()
                        .map(|code| format!("启动失败：{code}"))
                        .unwrap_or_else(|| format!("Gateway 已异常退出（{:?}）", exit.code()));
                }
            }
        }
        self.snapshot()
    }

    pub async fn start(&self) -> Result<QoderGatewayStatus, String> {
        #[cfg(not(target_os = "windows"))]
        {
            self.set_status(QoderGatewayStatus {
                phase: "missing".into(),
                message: "Qoder SDK Gateway sidecar 当前仅随 Windows 版本提供".into(),
                launcher_available: false,
                ..Default::default()
            });
            return Err("QODER_SDK_GATEWAY_WINDOWS_ONLY".into());
        }

        #[cfg(target_os = "windows")]
        {
            let mut inner = self.inner.lock().await;
            if let Some(child) = inner.child.as_mut() {
                if child.try_wait().ok().flatten().is_none() {
                    return Ok(self.snapshot());
                }
                inner.child = None;
                inner.pid = None;
            }
            if self.launcher_available() && self.resolve_launcher().is_none() {
                self.set_status(QoderGatewayStatus {
                    phase: "starting".into(),
                    message: "正在准备随附的 Qoder SDK Gateway".into(),
                    launcher_available: true,
                    ..Default::default()
                });
            }
            let launcher = match self.prepare_launcher().await {
                Ok(launcher) => launcher,
                Err(_) => {
                drop(inner);
                self.set_status(QoderGatewayStatus {
                    phase: "missing".into(),
                    message: "未找到随附的 Qoder SDK Gateway sidecar".into(),
                    launcher_available: false,
                    ..Default::default()
                });
                return Err("QODER_SDK_GATEWAY_LAUNCHER_MISSING".into());
                }
            };

            use process_wrap::tokio::{CommandWrap, KillOnDrop};
            use tokio::process::Command;
            let state_root = self
                .app
                .path()
                .app_local_data_dir()
                .map(|dir| dir.join("qoder-gateway"))
                .unwrap_or_else(|_| std::env::temp_dir().join("cc-switch-qoder-gateway"));
            std::fs::create_dir_all(&state_root)
                .map_err(|error| format!("QODER_SDK_GATEWAY_STATE_DIR_FAILED: {error}"))?;
            let mut command = Command::new("powershell.exe");
            let sdk_root = launcher.parent().and_then(|p|p.parent()).ok_or("SDK 组件目录无效")?;
            let (sdk_snapshot, sdk_components) = crate::sdk_official::snapshot(&self.app, &crate::sdk_runtime::runtime_components(sdk_root)?)?;
            command
                .arg("-NoProfile")
                .arg("-NonInteractive")
                .arg("-ExecutionPolicy")
                .arg("Bypass")
                .arg("-File")
                .arg(&launcher)
                .args(START_ARGS)
                .arg("-Port")
                .arg(DEFAULT_PORT.to_string())
                .env("QODER_SDK_GATEWAY_STATE_ROOT", &state_root)
                .env("CCSWITCH_OFFICIAL_SDK_STATE", &sdk_snapshot)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .kill_on_drop(true);
            let mut wrapped = CommandWrap::from(command);
            wrapped.wrap(KillOnDrop);
            {
                let mut flags = process_wrap::tokio::CreationFlags(Default::default());
                flags.0 .0 = 0x0800_0000; // CREATE_NO_WINDOW
                wrapped
                    .wrap(flags)
                    .wrap(process_wrap::tokio::JobObject);
            }
            let mut child = wrapped
                .spawn()
                .map_err(|error| format!("QODER_SDK_GATEWAY_SPAWN_FAILED: {error}"))?;
            let launcher_pid = child.id();
            let stdout = child.stdout().take();
            let stderr = child.stderr().take();
            inner.child = Some(child);
            inner.pid = launcher_pid;
            inner.loaded_root = launcher.parent().and_then(|p| p.parent()).map(Path::to_path_buf);
            inner.loaded_components = Some(sdk_components);
            drop(inner);

            self.set_status(QoderGatewayStatus {
                phase: "starting".into(),
                message: "正在启动 Qoder SDK Gateway（仅 CN PAT）".into(),
                pid: launcher_pid,
                port: DEFAULT_PORT,
                launcher_available: true,
                last_error: None,
            });
            if let Some(stdout) = stdout {
                spawn_reader(stdout, true, self.status.clone());
            }
            if let Some(stderr) = stderr {
                spawn_reader(stderr, false, self.status.clone());
            }
            Ok(self.snapshot())
        }
    }

    pub async fn ensure_ready(&self) -> Result<QoderGatewayStatus, String> {
        self.start().await?;
        let deadline = tokio::time::Instant::now() + Duration::from_secs(190);
        loop {
            let status = self.status().await;
            match status.phase.as_str() {
                "running" => return Ok(status),
                "starting" if tokio::time::Instant::now() < deadline => {
                    tokio::time::sleep(Duration::from_millis(200)).await;
                }
                "starting" => return Err("网关初始化尚未完成，请稍后重试（QODER_SDK_GATEWAY_READY_TIMEOUT）".into()),
                _ => return Err(format!("{}{}", status.message,
                    status.last_error.map(|code| format!(" ({code})")).unwrap_or_default())),
            }
        }
    }

    pub async fn stop(&self) -> Result<QoderGatewayStatus, String> {
        let child = {
            let mut inner = self.inner.lock().await;
            inner.pid = None;
            inner.loaded_root = None;
            inner.loaded_components = None;
            inner.child.take()
        };
        if let Some(mut child) = child {
            if let Some(stdin) = child.stdin().take() {
                drop(stdin);
            }
            let graceful = tokio::time::timeout(STOP_WAIT, child.wait()).await;
            let forced = match graceful {
                Ok(Ok(_)) => false,
                Ok(Err(error)) => return Err(format!("QODER_SDK_GATEWAY_STOP_FAILED: {error}")),
                Err(_) => {
                    let _ = child.start_kill();
                    let _ = tokio::time::timeout(Duration::from_secs(5), child.wait()).await;
                    true
                }
            };
            self.set_status(QoderGatewayStatus {
                phase: "stopped".into(),
                message: if forced {
                    "已停止（超时后清理进程树）".into()
                } else {
                    "已停止".into()
                },
                port: DEFAULT_PORT,
                launcher_available: self.launcher_available(),
                ..Default::default()
            });
        } else {
            self.set_status(QoderGatewayStatus {
                phase: "stopped".into(),
                message: "已停止".into(),
                port: DEFAULT_PORT,
                launcher_available: self.launcher_available(),
                ..Default::default()
            });
        }
        Ok(self.snapshot())
    }

    pub async fn restart(&self) -> Result<QoderGatewayStatus, String> {
        self.stop().await?;
        self.start().await
    }
}

fn launcher_in_root(root: &Path) -> PathBuf {
    root.join("scripts/start_qoder_sdk_gateway.ps1")
}

// 启动、SDK 状态读取及网页登录会同时准备组件，共用串行门与版本目录。
static SIDECAR_PREPARATION: Mutex<()> = Mutex::new(());
const SIDECAR_REQUIRED_FILES: [&str; 6] = [
    "scripts/start_qoder_sdk_gateway.ps1",
    "scripts/codebuddy_sdk_login.mjs",
    "runtime/node-tools/node_modules/node/bin/node.exe",
    "runtime/audit-tools/node_modules/bun/bin/bun.exe",
    "config/model-integration-codebuddy-sdk.json",
    "config/sdk-runtime.json",
];

fn sidecar_complete(root: &Path) -> bool {
    SIDECAR_REQUIRED_FILES.iter().all(|file| root.join(file).is_file())
}

fn prepare_bundled_runtime(archive: &Path, state_root: &Path) -> Result<PathBuf, String> {
    let _guard = SIDECAR_PREPARATION.lock().map_err(|_| "QODER_SDK_GATEWAY_PREPARATION_LOCK_FAILED")?;
    let digest = sha256_file(archive)?;
    let root = state_root.join("bundled-runtimes").join(&digest);
    extract_sidecar_with_digest(archive, &root, &digest)?;
    Ok(root)
}

pub(crate) fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file = File::open(path).map_err(|error| format!("QODER_SDK_GATEWAY_ARCHIVE_OPEN_FAILED: {error}"))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 1024 * 1024];
    loop {
        let count = file.read(&mut buffer).map_err(|error| format!("QODER_SDK_GATEWAY_ARCHIVE_READ_FAILED: {error}"))?;
        if count == 0 { break; }
        hasher.update(&buffer[..count]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

#[cfg(test)]
pub(crate) fn extract_sidecar_if_needed(archive: &Path, root: &Path) -> Result<(), String> {
    let _guard = SIDECAR_PREPARATION.lock().map_err(|_| "QODER_SDK_GATEWAY_PREPARATION_LOCK_FAILED")?;
    let digest = sha256_file(archive)?;
    extract_sidecar_with_digest(archive, root, &digest)
}

fn extract_sidecar_with_digest(archive: &Path, root: &Path, digest: &str) -> Result<(), String> {
    let marker = root.join(".archive.sha256");
    if sidecar_complete(root)
        && std::fs::read_to_string(&marker).ok().is_some_and(|saved| saved.trim() == digest)
    {
        return Ok(());
    }
    let parent = root.parent().ok_or("QODER_SDK_GATEWAY_EXTRACT_PARENT_INVALID")?;
    std::fs::create_dir_all(parent)
        .map_err(|error| format!("QODER_SDK_GATEWAY_EXTRACT_DIR_FAILED: {error}"))?;
    let staging = tempfile::Builder::new().prefix(".sdk-prepare-").tempdir_in(parent)
        .map_err(|error| format!("QODER_SDK_GATEWAY_EXTRACT_STAGE_FAILED: {error}"))?;
    let file = File::open(archive).map_err(|error| format!("QODER_SDK_GATEWAY_ARCHIVE_OPEN_FAILED: {error}"))?;
    let mut zip = zip::ZipArchive::new(file)
        .map_err(|error| format!("QODER_SDK_GATEWAY_ARCHIVE_INVALID: {error}"))?;
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index)
            .map_err(|error| format!("QODER_SDK_GATEWAY_ARCHIVE_ENTRY_FAILED: {error}"))?;
        let relative = entry.enclosed_name()
            .ok_or_else(|| "QODER_SDK_GATEWAY_ARCHIVE_PATH_INVALID".to_string())?
            .to_path_buf();
        let output = staging.path().join(relative);
        if entry.is_dir() {
            std::fs::create_dir_all(&output)
                .map_err(|error| format!("QODER_SDK_GATEWAY_EXTRACT_DIR_FAILED: {error}"))?;
            continue;
        }
        if let Some(parent) = output.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("QODER_SDK_GATEWAY_EXTRACT_DIR_FAILED: {error}"))?;
        }
        let mut destination = File::create(&output)
            .map_err(|error| format!("QODER_SDK_GATEWAY_EXTRACT_FILE_FAILED: {error}"))?;
        io::copy(&mut entry, &mut destination)
            .map_err(|error| format!("QODER_SDK_GATEWAY_EXTRACT_FILE_FAILED: {error}"))?;
    }
    if !sidecar_complete(staging.path()) {
        return Err("QODER_SDK_GATEWAY_ARCHIVE_COMPONENTS_MISSING".into());
    }
    std::fs::write(staging.path().join(".archive.sha256"), digest)
        .map_err(|error| format!("QODER_SDK_GATEWAY_EXTRACT_MARKER_FAILED: {error}"))?;
    if root.exists() {
        return Err("QODER_SDK_GATEWAY_CACHE_INCOMPLETE: 已有组件目录不完整，原目录已保留，未覆盖在用文件".into());
    }
    std::fs::rename(staging.path(), root)
        .map_err(|error| format!("QODER_SDK_GATEWAY_EXTRACT_PUBLISH_FAILED: {error}"))?;
    Ok(())
}

fn spawn_reader<R>(reader: R, stdout: bool, status: Arc<Mutex<QoderGatewayStatus>>)
where
    R: tokio::io::AsyncRead + Unpin + Send + 'static,
{
    use tokio::io::{AsyncBufReadExt, BufReader};
    tauri::async_runtime::spawn(async move {
        let mut lines = BufReader::new(reader).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            if stdout {
                if let Some((pid, port)) = parse_ready_line(&line) {
                    if let Ok(mut current) = status.lock() {
                        current.phase = "running".into();
                        current.message = format!("运行中 · 127.0.0.1:{port}");
                        current.pid = Some(pid);
                        current.port = port;
                        current.last_error = None;
                    }
                }
            } else if let Some(code) = safe_error_code(&line) {
                log::warn!("[QoderGateway] {code}");
                if let Ok(mut current) = status.lock() {
                    current.last_error = Some(code.to_string());
                }
            }
        }
    });
}

pub(crate) fn parse_ready_line(line: &str) -> Option<(u32, u16)> {
    let value: serde_json::Value = serde_json::from_str(line.trim()).ok()?;
    let pid = value.get("pid")?.as_u64()?;
    let port = value.get("port")?.as_u64()?;
    (pid <= u32::MAX as u64 && (1..=65535).contains(&port))
        .then_some((pid as u32, port as u16))
}

fn safe_error_code(line: &str) -> Option<&str> {
    let value = line.trim();
    (value.len() >= 4
        && value.len() <= 96
        && value.as_bytes().first().is_some_and(u8::is_ascii_uppercase)
        && value
            .bytes()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_'))
    .then_some(value)
}

pub async fn stop_before_exit(app_handle: &AppHandle) {
    if let Some(gateway) = app_handle.try_state::<QoderGateway>() {
        if let Err(error) = gateway.stop().await {
            log::warn!("[QoderGateway] 退出停止失败: {error}");
        }
    }
}

const GATEWAY_KEY_TARGET: &str = "CodexCNProviderKit/QoderSdkGateway/v1";

fn valid_gateway_key(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

#[cfg(target_os = "windows")]
fn windows_gateway_key() -> Result<Option<String>, String> {
    use windows_sys::Win32::Security::Credentials::{
        CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE,
        CRED_TYPE_GENERIC,
    };

    fn wide(value: &str) -> Vec<u16> {
        value.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn read() -> Result<Option<String>, String> {
        let mut target = wide(GATEWAY_KEY_TARGET);
        let mut raw: *mut CREDENTIALW = std::ptr::null_mut();
        let found = unsafe { CredReadW(target.as_mut_ptr(), CRED_TYPE_GENERIC, 0, &mut raw) };
        if found == 0 {
            let code = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
            return if code == 1168 {
                Ok(None)
            } else {
                Err(format!("QODER_SDK_GATEWAY_KEY_READ_FAILED_{code}"))
            };
        }
        let credential = unsafe { &*raw };
        if credential.CredentialBlob.is_null()
            || credential.CredentialBlobSize == 0
            || credential.CredentialBlobSize > 1024
            || credential.CredentialBlobSize % 2 != 0
        {
            unsafe { CredFree(raw.cast()) };
            return Err("QODER_SDK_GATEWAY_KEY_FORMAT_INVALID".into());
        }
        let bytes = unsafe {
            std::slice::from_raw_parts(
                credential.CredentialBlob,
                credential.CredentialBlobSize as usize,
            )
        };
        let units: Vec<u16> = bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        let value = String::from_utf16(&units).map_err(|_| "QODER_SDK_GATEWAY_KEY_FORMAT_INVALID")?;
        unsafe { CredFree(raw.cast()) };
        valid_gateway_key(&value)
            .then_some(Some(value))
            .ok_or_else(|| "QODER_SDK_GATEWAY_KEY_FORMAT_INVALID".into())
    }

    fn write(key: &str) -> Result<(), String> {
        let mut target = wide(GATEWAY_KEY_TARGET);
        let mut comment = wide("Local Qoder SDK Gateway key for CC Switch");
        let mut user = wide("CodexCNProviderKit");
        let mut blob: Vec<u8> = key
            .encode_utf16()
            .flat_map(|unit| unit.to_le_bytes())
            .collect();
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
            return Err(format!("QODER_SDK_GATEWAY_KEY_SAVE_FAILED_{code}"));
        }
        Ok(())
    }

    if let Some(existing) = read()? {
        return Ok(Some(existing));
    }
    let key = format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    );
    write(&key)?;
    Ok(Some(key))
}

#[cfg(target_os = "windows")]
fn ensure_gateway_key() -> Result<String, String> {
    windows_gateway_key()?.ok_or_else(|| "QODER_SDK_GATEWAY_KEY_MISSING".into())
}

#[cfg(not(target_os = "windows"))]
fn ensure_gateway_key() -> Result<String, String> {
    Err("QODER_SDK_GATEWAY_WINDOWS_ONLY".into())
}

#[tauri::command]
pub fn get_qoder_gateway_local_key() -> Result<String, String> {
    ensure_gateway_key()
}

#[derive(serde::Deserialize, Serialize)]
pub struct QoderQueueStatus {
    region: String,
    model: String,
    local: bool,
    elapsed_ms: Option<u64>,
    service_available: Option<bool>,
}

#[tauri::command]
pub async fn get_qoder_gateway_queue_status(state: State<'_, QoderGateway>) -> Result<Vec<QoderQueueStatus>, String> {
    if state.status().await.phase != "running" {
        return Ok(Vec::new());
    }
    #[derive(serde::Deserialize)]
    struct QueueResponse {
        queues: Vec<QoderQueueStatus>,
    }
    let key = ensure_gateway_key()?;
    let client = reqwest::Client::builder().no_proxy().redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(2)).build().map_err(|_| "无法初始化队列状态查询")?;
    let response = client.get(format!("http://127.0.0.1:{DEFAULT_PORT}/queue-status"))
        .bearer_auth(key).send().await.map_err(|_| "无法查询网关队列状态")?;
    let response = response.error_for_status().map_err(|_| "网关队列状态接口不可用")?;
    Ok(response.json::<QueueResponse>().await.map_err(|_| "网关队列状态格式无效")?.queues)
}

#[tauri::command]
pub async fn add_qoder_gateway_account(app: AppHandle, state: State<'_, QoderGateway>, region: String,
    pat: String, preferred_account: Option<String>) -> Result<String, String> {
    if !matches!(region.as_str(), "cn" | "global") {
        return Err("Qoder 地区无效".into());
    }
    let pat = pat.trim();
    if !(23..=1024).contains(&pat.len()) || !pat.starts_with("pt-")
        || !pat[3..].bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err("Qoder PAT 格式无效".into());
    }
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::Security::Credentials::{
            CredReadW, CredFree, CREDENTIALW, CRED_TYPE_GENERIC,
        };
        use tokio::io::AsyncWriteExt;
        let directory = app.path().app_local_data_dir().map_err(|_| "无法定位网关数据目录")?
            .join("qoder-gateway/accounts");
        std::fs::create_dir_all(&directory).map_err(|_| "无法创建网关账号目录")?;
        let mut registrations = Vec::new();
        for entry in std::fs::read_dir(&directory).map_err(|_| "无法读取 Qoder 账号登记")? {
            let entry = entry.map_err(|_| "无法读取 Qoder 账号登记")?;
            let id = entry.file_name().to_string_lossy().into_owned();
            let Some(suffix) = id.strip_prefix(&format!("{region}-")) else { continue; };
            if suffix.len() != 32 || !suffix.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) { continue; }
            // 只复用先前官方核实后保存的同区身份；支持旧PAT已失效时轮换。
            if let Ok(bytes) = std::fs::read(entry.path()) {
                if let Ok(info) = serde_json::from_slice::<serde_json::Value>(&bytes) {
                    if let Some(user_id) = info["user_id"].as_str().filter(|id| !id.is_empty()
                        && id.len() <= 256 && !id.chars().any(char::is_control)) {
                        if info["region"].as_str() == Some(region.as_str()) {
                            registrations.push(serde_json::json!({"id": id, "user_id": user_id}));
                            continue;
                        }
                    }
                }
            }
            let target: Vec<u16> = format!("CCSwitch/QoderGateway/PAT/{id}").encode_utf16().chain(Some(0)).collect();
            let mut raw: *mut CREDENTIALW = std::ptr::null_mut();
            if unsafe { CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut raw) } == 0 {
                // 无凭据的历史标记不能证实身份，不据此覆盖或悄悄新增重复登记。
                return Err("旧 Qoder 登记凭据不可读，未新增或覆盖账号".into());
            }
            let credential = unsafe { &*raw };
            let valid = !credential.CredentialBlob.is_null() && credential.CredentialBlobSize >= 46
                && credential.CredentialBlobSize <= 2048 && credential.CredentialBlobSize % 2 == 0;
            let value = if valid {
                let bytes = unsafe { std::slice::from_raw_parts(credential.CredentialBlob, credential.CredentialBlobSize as usize) };
                let mut units: Vec<u16> = bytes.chunks_exact(2).map(|p| u16::from_le_bytes([p[0], p[1]])).collect();
                let value = String::from_utf16(&units); units.fill(0); value.ok()
            } else { None };
            unsafe { CredFree(raw.cast()) };
            let value = value.ok_or("旧 Qoder 登记凭据无效，未新增或覆盖账号")?;
            registrations.push(serde_json::json!({"id": id, "token": value}));
        }
        let launcher = state.prepare_launcher().await?;
        let root = launcher.parent().and_then(|scripts| scripts.parent())
            .ok_or("QODER_SDK_GATEWAY_SIDECAR_ROOT_INVALID")?;
        let mut command = tokio::process::Command::new(root.join("runtime/node-tools/node_modules/node/bin/node.exe"));
        let (sdk_snapshot, _) = crate::sdk_official::snapshot(&app, &crate::sdk_runtime::runtime_components(&root)?)?;
        command.env("CCSWITCH_OFFICIAL_SDK_STATE", sdk_snapshot);
        command.arg(root.join("scripts/qoder_sdk_account_identity.mjs"))
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null())
            .kill_on_drop(true).creation_flags(0x08000000);
        let mut child = command.spawn().map_err(|_| "无法启动 Qoder 官方身份核对")?;
        let mut payload = serde_json::to_vec(&serde_json::json!({"region": region, "token": pat,
            "registrations": registrations, "preferred": preferred_account})).map_err(|_| "无法准备账号核对")?;
        let mut stdin = child.stdin.take().ok_or("账号核对输入不可用")?;
        let sent = stdin.write_all(&payload).await;
        payload.fill(0);
        sent.map_err(|_| "账号核对输入失败")?;
        drop(stdin);
        let output = tokio::time::timeout(Duration::from_secs(300), child.wait_with_output()).await
            .map_err(|_| "Qoder 身份核对超时，未新增或覆盖账号")?
            .map_err(|_| "Qoder 身份核对失败，未新增或覆盖账号")?;
        if !output.status.success() || output.stdout.len() > 65536 {
            return Err("无法通过官方接口核实 Qoder 账号，未新增或覆盖账号".into());
        }
        let identity: account_storage::Identity = serde_json::from_slice(&output.stdout)
            .map_err(|_| "QODER_ACCOUNT_IDENTITY_INVALID")?;
        let registered: Vec<String> = registrations.iter().filter_map(|row| row["id"].as_str().map(String::from)).collect();
        account_storage::persist(&directory, &region, &pat, &identity, &registered)
    }
    #[cfg(not(target_os = "windows"))]
    Err("当前只支持 Windows 凭据管理器".into())
}

#[tauri::command]
pub async fn get_qoder_gateway_status(state: State<'_, QoderGateway>) -> Result<QoderGatewayStatus, String> {
    Ok(state.status().await)
}

#[tauri::command]
pub async fn start_qoder_gateway(state: State<'_, QoderGateway>) -> Result<QoderGatewayStatus, String> {
    state.start().await
}

#[tauri::command]
pub async fn stop_qoder_gateway(state: State<'_, QoderGateway>) -> Result<QoderGatewayStatus, String> {
    state.stop().await
}

#[tauri::command]
pub async fn restart_qoder_gateway(state: State<'_, QoderGateway>) -> Result<QoderGatewayStatus, String> {
    state.restart().await?;
    state.ensure_ready().await
}

#[tauri::command]
pub async fn copy_qoder_gateway_key_to_clipboard() -> Result<bool, String> {
    let key = tokio::task::spawn_blocking(ensure_gateway_key)
        .await
        .map_err(|error| format!("QODER_SDK_GATEWAY_KEY_TASK_FAILED: {error}"))??;
    tokio::task::spawn_blocking(move || {
        let mut clipboard = arboard::Clipboard::new()
            .map_err(|error| format!("QODER_SDK_GATEWAY_CLIPBOARD_FAILED: {error}"))?;
        clipboard
            .set_text(key)
            .map_err(|error| format!("QODER_SDK_GATEWAY_CLIPBOARD_FAILED: {error}"))?;
        Ok(true)
    })
    .await
    .map_err(|error| format!("QODER_SDK_GATEWAY_CLIPBOARD_TASK_FAILED: {error}"))?
}

#[cfg(test)]
#[path = "qoder_gateway_cache_tests.rs"]
mod cache_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};
    use zip::write::SimpleFileOptions;

    fn archive(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        for (name, data) in entries {
            writer.start_file(*name, options).unwrap();
            writer.write_all(data).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    #[test]
    fn ready_line_extracts_gateway_process_only() {
        assert_eq!(
            parse_ready_line(r#"{"pid":39632,"host":"127.0.0.1","port":8090}"#),
            Some((39632, 8090))
        );
        assert_eq!(parse_ready_line("QODER_SDK_GATEWAY_START_FAILED"), None);
        assert_eq!(parse_ready_line(r#"{"pid":1,"port":0}"#), None);
    }

    #[test]
    fn stderr_keeps_fixed_error_codes_only() {
        assert_eq!(safe_error_code("QODER_SDK_GATEWAY_PAT_MISSING_CN"), Some("QODER_SDK_GATEWAY_PAT_MISSING_CN"));
        assert_eq!(safe_error_code("Bearer secret value"), None);
        assert_eq!(safe_error_code("pt-abc123"), None);
    }

    #[test]
    fn gateway_key_must_be_64_lowercase_hex_chars() {
        assert!(valid_gateway_key(&"a".repeat(64)));
        assert!(!valid_gateway_key(&"A".repeat(64)));
        assert!(!valid_gateway_key(&"a".repeat(63)));
        assert!(!valid_gateway_key(&format!("{}g", "a".repeat(63))));
    }

    #[test]
    fn sidecar_archive_extracts_once_and_rejects_parent_paths() {
        let directory = tempfile::tempdir().unwrap();
        let archive_path = directory.path().join("sidecar.zip");
        let root = directory.path().join("sidecar");
        std::fs::write(
            &archive_path,
            archive(&[
                ("scripts/start_qoder_sdk_gateway.ps1", b"# test"),
                ("scripts/codebuddy_sdk_login.mjs", b"fixture"),
                ("runtime/node-tools/node_modules/node/bin/node.exe", b"fixture"),
                ("runtime/audit-tools/node_modules/bun/bin/bun.exe", b"fixture"),
                ("config/model-integration-codebuddy-sdk.json", b"{}"),
                ("config/sdk-runtime.json", b"{}"),
                ("runtime/probe.txt", b"ok"),
            ]),
        )
        .unwrap();

        extract_sidecar_if_needed(&archive_path, &root).unwrap();
        assert!(launcher_in_root(&root).is_file());
        assert_eq!(std::fs::read(root.join("runtime/probe.txt")).unwrap(), b"ok");
        let marker = std::fs::read(root.join(".archive.sha256")).unwrap();
        extract_sidecar_if_needed(&archive_path, &root).unwrap();
        assert_eq!(std::fs::read(root.join(".archive.sha256")).unwrap(), marker);

        let bad_archive = directory.path().join("bad.zip");
        std::fs::write(&bad_archive, archive(&[("../escape.txt", b"no")])).unwrap();
        assert_eq!(
            extract_sidecar_if_needed(&bad_archive, &root).unwrap_err(),
            "QODER_SDK_GATEWAY_ARCHIVE_PATH_INVALID"
        );
        assert!(!directory.path().join("escape.txt").exists());
    }
}
