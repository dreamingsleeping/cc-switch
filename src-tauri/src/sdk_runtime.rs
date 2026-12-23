//! 独立 SDK 组件包：复用应用更新公钥，验证后供下次网关启动使用。
use base64::Engine;
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
use tauri::{AppHandle, Manager, State};
use tokio::io::AsyncWriteExt;

const FEED: &str =
    "https://github.com/dreamingsleeping/cc-switch/releases/download/runqu-sdk-runtime/latest.json";
const IDS: [&str; 4] = [
    "qoder-cn",
    "qoder-global",
    "codebuddy-cn",
    "codebuddy-global",
];
static LATEST: tokio::sync::Mutex<Option<VerifiedManifest>> = tokio::sync::Mutex::const_new(None);
static INSTALL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Component {
    pub id: String,
    pub version: String,
    pub cli_version: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct RuntimeInfo {
    generation: u64,
    version: String,
    components: Vec<Component>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    schema: String,
    protocol: u32,
    platform: String,
    #[serde(flatten)]
    info: RuntimeInfo,
    sha256: String,
    bytes: u64,
    download_url: String,
}

#[derive(Clone)]
struct VerifiedManifest {
    manifest: Manifest,
    raw: Vec<u8>,
    signature: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeStatus {
    pub components: Vec<Component>,
    pub loaded_components: Option<Vec<Component>>,
    pub latest_components: Option<Vec<Component>>,
    pub installed_version: Option<String>,
    pub available_version: Option<String>,
    pub update_available: bool,
    pub pending_load: bool,
}

fn runtime_dir(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_local_data_dir()
        .map(|p| p.join("qoder-gateway/sdk-runtimes"))
        .map_err(|e| format!("无法定位 SDK 组件目录：{e}"))
}

fn valid_digest(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn validate_manifest(m: &Manifest) -> Result<(), String> {
    let mut ids: Vec<_> = m.info.components.iter().map(|c| c.id.as_str()).collect();
    ids.sort_unstable();
    let mut expected = IDS.to_vec();
    expected.sort_unstable();
    if m.schema != "ccswitch-sdk-runtime/v1"
        || m.protocol != 1
        || m.platform != "windows-x64"
        || !valid_digest(&m.sha256)
        || !(1..=512 * 1024 * 1024).contains(&m.bytes)
        || m.info.generation == 0
        || m.info.version.is_empty()
        || m.info.version.len() > 64
        || !m
            .info
            .version
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b".-_".contains(&c))
        || ids != expected
        || m.info
            .components
            .iter()
            .any(|c| c.version.is_empty() || c.cli_version.is_empty())
        || !m.download_url.starts_with(
            "https://github.com/dreamingsleeping/cc-switch/releases/download/runqu-sdk-runtime/",
        )
    {
        return Err("SDK 更新清单格式或兼容协议不受支持，未安装".into());
    }
    Ok(())
}

fn verify_manifest(raw: &[u8], signature: &str) -> Result<Manifest, String> {
    if raw.len() > 65536 || signature.len() > 16384 {
        return Err("SDK 更新清单超出大小限制".into());
    }
    let config: serde_json::Value =
        serde_json::from_str(include_str!("../tauri.conf.json")).map_err(|e| e.to_string())?;
    let encoded_key = config["plugins"]["updater"]["pubkey"]
        .as_str()
        .ok_or("更新公钥缺失")?;
    let decode = |text: &str| {
        base64::engine::general_purpose::STANDARD
            .decode(text.trim())
            .map_err(|_| "SDK 更新签名编码无效".to_string())
    };
    let key = String::from_utf8(decode(encoded_key)?).map_err(|_| "更新公钥无效")?;
    let signature = String::from_utf8(decode(signature)?).map_err(|_| "SDK 更新签名无效")?;
    let key = minisign_verify::PublicKey::decode(&key).map_err(|_| "更新公钥无效")?;
    let signature =
        minisign_verify::Signature::decode(&signature).map_err(|_| "SDK 更新签名无效")?;
    key.verify(raw, &signature, false)
        .map_err(|_| "SDK 更新验签失败，未安装")?;
    let manifest: Manifest =
        serde_json::from_slice(raw).map_err(|e| format!("SDK 更新清单无效：{e}"))?;
    validate_manifest(&manifest)?;
    Ok(manifest)
}

fn read_info(root: &Path) -> Result<RuntimeInfo, String> {
    let file = root.join("config/sdk-runtime.json");
    if file.is_file() {
        return serde_json::from_slice(&std::fs::read(file).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string());
    }
    // 兼容初次安装前的内嵌组件；版本从各自实际包读取，不猜测。
    let mut components = Vec::new();
    for (id, relative) in [
        ("qoder-cn", "runtime/dependency-upgrade-20261218/sdk-cn/node_modules/@qodercn-ai/qodercn-agent-sdk/package.json"),
        ("qoder-global", "runtime/dependency-upgrade-20261218/sdk-global/node_modules/@qoder-ai/qoder-agent-sdk/package.json"),
    ] {
        let p: serde_json::Value = serde_json::from_slice(&std::fs::read(root.join(relative)).map_err(|e| format!("SDK 版本读取失败：{e}"))?).map_err(|e| e.to_string())?;
        components.push(Component {id:id.into(), version:p["version"].as_str().ok_or("SDK 版本缺失")?.into(),
            cli_version:p["qoderCliVersion"].as_str().ok_or("SDK 配套 CLI 版本缺失")?.into()});
    }
    let p: serde_json::Value = serde_json::from_slice(
        &std::fs::read(root.join("config/model-integration-codebuddy-sdk.json"))
            .map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    for id in ["codebuddy-cn", "codebuddy-global"] {
        components.push(Component {
            id: id.into(),
            version: p["version"].as_str().ok_or("SDK 版本缺失")?.into(),
            cli_version: p["cli_version"]
                .as_str()
                .ok_or("SDK 配套 CLI 版本缺失")?
                .into(),
        });
    }
    Ok(RuntimeInfo {
        generation: 0,
        version: "bundled".into(),
        components,
    })
}

pub fn selected_root(app: &AppHandle, bundled: &Path) -> Result<PathBuf, String> {
    let dir = runtime_dir(app)?;
    selected_root_in(&dir, bundled)
}

fn selected_root_in(dir: &Path, bundled: &Path) -> Result<PathBuf, String> {
    let pointer = dir.join("selected");
    if !pointer.exists() {
        return Ok(bundled.to_path_buf());
    }
    let digest = std::fs::read_to_string(pointer).map_err(|e| e.to_string())?;
    let digest = digest.trim();
    if !valid_digest(digest) {
        return Err("SDK 组件选择记录无效，未切回旧版本".into());
    }
    let root = dir.join(digest);
    let manifest = verify_manifest(
        &std::fs::read(root.join("verified-manifest.json")).map_err(|e| e.to_string())?,
        &std::fs::read_to_string(root.join("verified-manifest.sig")).map_err(|e| e.to_string())?,
    )?;
    if manifest.sha256 != digest
        || std::fs::read_to_string(root.join(".archive.sha256"))
            .ok()
            .as_deref()
            != Some(digest)
    {
        return Err("SDK 组件摘要记录不一致，未加载".into());
    }
    if read_info(bundled)?.generation >= manifest.info.generation {
        return Ok(bundled.to_path_buf());
    }
    Ok(root)
}

async fn status(gateway: &crate::qoder_gateway::QoderGateway) -> Result<RuntimeStatus, String> {
    let root = gateway.sidecar_root().await?;
    let installed = read_info(&root)?;
    let loaded = gateway
        .loaded_sidecar_root()
        .await
        .map(|p| read_info(&p))
        .transpose()?;
    let latest = LATEST.lock().await;
    let latest = latest.as_ref().map(|v| &v.manifest);
    Ok(RuntimeStatus {
        components: installed.components,
        loaded_components: loaded.as_ref().map(|i| i.components.clone()),
        latest_components: latest.map(|m| m.info.components.clone()),
        installed_version: Some(installed.version),
        available_version: latest.map(|m| m.info.version.clone()),
        update_available: latest.is_some_and(|m| m.info.generation > installed.generation),
        pending_load: loaded.is_some_and(|i| i.generation < installed.generation),
    })
}

#[tauri::command]
pub async fn get_sdk_runtime_status(
    gateway: State<'_, crate::qoder_gateway::QoderGateway>,
) -> Result<RuntimeStatus, String> {
    status(&gateway).await
}

fn install_archive(
    directory: &Path,
    archive: &Path,
    staged: &Path,
    verified: &VerifiedManifest,
) -> Result<(), String> {
    let manifest = verify_manifest(&verified.raw, &verified.signature)?;
    if std::fs::metadata(archive).map_err(|e| e.to_string())?.len() != manifest.bytes
        || crate::qoder_gateway::sha256_file(archive)? != manifest.sha256
    {
        return Err("SDK 更新包大小或摘要不符，未安装".into());
    }
    crate::qoder_gateway::extract_sidecar_if_needed(archive, staged)?;
    let info = read_info(staged)?;
    if info.generation != manifest.info.generation
        || info.version != manifest.info.version
        || info.components != manifest.info.components
    {
        return Err("SDK 更新包内容与签名清单不一致，未选择".into());
    }
    let mut check = std::process::Command::new(
        staged.join("runtime/node-tools/node_modules/node/bin/node.exe"),
    );
    check
        .arg(staged.join("scripts/model_integration_codebuddy_runtime.mjs"))
        .arg("--check-sdk")
        .current_dir(staged);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        check.creation_flags(0x0800_0000);
    }
    let checked = check
        .output()
        .map_err(|e| format!("SDK 零模型来源检查无法执行：{e}"))?;
    let receipt: serde_json::Value =
        serde_json::from_slice(&checked.stdout).map_err(|_| "SDK 零模型来源检查未返回有效回执")?;
    if !checked.status.success()
        || receipt["query_created"] != false
        || receipt["model_requests"] != 0
        || receipt["sdk"].as_str()
            != info
                .components
                .iter()
                .find(|c| c.id == "codebuddy-cn")
                .map(|c| c.version.as_str())
    {
        return Err("SDK 零模型来源检查失败，未选择新组件包".into());
    }
    std::fs::write(staged.join("verified-manifest.json"), &verified.raw)
        .map_err(|e| e.to_string())?;
    std::fs::write(staged.join("verified-manifest.sig"), &verified.signature)
        .map_err(|e| e.to_string())?;
    let target = directory.join(&manifest.sha256);
    if target.exists() {
        return Err("该 SDK 目录已存在，请检查之前的更新结果；未覆盖".into());
    }
    std::fs::rename(staged, &target).map_err(|e| e.to_string())?;
    // 同卷临时文件替换选择指针；旧目录保留，运行中的进程不重启、不替换文件。
    let mut pointer = tempfile::NamedTempFile::new_in(directory).map_err(|e| e.to_string())?;
    std::io::Write::write_all(&mut pointer, manifest.sha256.as_bytes())
        .map_err(|e| e.to_string())?;
    pointer
        .persist(directory.join("selected"))
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn check_sdk_runtime_updates(
    gateway: State<'_, crate::qoder_gateway::QoderGateway>,
) -> Result<RuntimeStatus, String> {
    let client = crate::proxy::http_client::get_for_url(FEED);
    let raw = client
        .get(FEED)
        .timeout(Duration::from_secs(30))
        .send()
        .await
        .map_err(|e| format!("SDK 更新检查失败：{e}"))?
        .error_for_status()
        .map_err(|e| format!("SDK 更新检查失败：{e}"))?
        .bytes()
        .await
        .map_err(|e| e.to_string())?;
    let signature = client
        .get(format!("{FEED}.sig"))
        .timeout(Duration::from_secs(30))
        .send()
        .await
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?
        .text()
        .await
        .map_err(|e| e.to_string())?;
    let manifest = verify_manifest(&raw, &signature)?;
    *LATEST.lock().await = Some(VerifiedManifest {
        manifest,
        raw: raw.to_vec(),
        signature,
    });
    status(&gateway).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signed() -> VerifiedManifest {
        let raw = include_bytes!("../../tests/fixtures/sdk-runtime-latest.json").to_vec();
        let signature =
            include_str!("../../tests/fixtures/sdk-runtime-latest.json.sig").to_string();
        let manifest = verify_manifest(&raw, &signature).unwrap();
        VerifiedManifest {
            manifest,
            raw,
            signature,
        }
    }

    #[test]
    fn signed_manifest_is_verified_and_tampered_manifest_is_rejected() {
        let valid = signed();
        assert_eq!(valid.manifest.info.components.len(), 4);
        assert_eq!(valid.manifest.info.components[2].version, "0.3.318");
        let mut changed = valid.raw.clone();
        changed[0] = b'[';
        assert!(verify_manifest(&changed, &valid.signature).is_err());
    }

    #[test]
    fn unsupported_protocol_duplicate_regions_and_untrusted_download_are_rejected() {
        let original = signed().manifest;
        let mut protocol = original.clone();
        protocol.protocol = 2;
        let mut duplicate = original.clone();
        duplicate.info.components[1].id = "qoder-cn".into();
        let mut url = original.clone();
        url.download_url = "https://example.com/runtime.zip".into();
        for invalid in [protocol, duplicate, url] {
            assert!(validate_manifest(&invalid).is_err());
        }
    }

    #[test]
    fn invalid_selection_pointer_does_not_silently_fall_back() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("selected"), "../other").unwrap();
        assert!(selected_root_in(dir.path(), Path::new("bundled")).is_err());
    }

    #[test]
    #[ignore = "需要显式提供本次签名 SDK 包；只写隔离目录，不认证或推理"]
    fn signed_runtime_installs_and_selects_without_replacing_existing_runtime() {
        let archive = PathBuf::from(
            std::env::var_os("CCSWITCH_SDK_TEST_ARCHIVE")
                .expect("Explicit signed archive required"),
        );
        let verified = signed();
        let dir = tempfile::tempdir().unwrap();
        let bundled = dir.path().join("bundled");
        std::fs::create_dir_all(bundled.join("config")).unwrap();
        let old = RuntimeInfo {
            generation: 0,
            version: "old".into(),
            components: verified.manifest.info.components.clone(),
        };
        std::fs::write(
            bundled.join("config/sdk-runtime.json"),
            serde_json::to_vec(&old).unwrap(),
        )
        .unwrap();
        std::fs::write(bundled.join("existing-session"), "preserve").unwrap();
        install_archive(dir.path(), &archive, &dir.path().join("staged"), &verified).unwrap();
        let selected = selected_root_in(dir.path(), &bundled).unwrap();
        assert_ne!(selected, bundled);
        assert_eq!(
            read_info(&selected).unwrap().version,
            verified.manifest.info.version
        );
        assert_eq!(
            std::fs::read_to_string(bundled.join("existing-session")).unwrap(),
            "preserve"
        );
        assert_eq!(read_info(&bundled).unwrap().generation, 0);
        // 新客户端随附更高版本时，不再选择较旧的缓存组件包。
        let newer = RuntimeInfo {
            generation: verified.manifest.info.generation + 1,
            ..old
        };
        std::fs::write(
            bundled.join("config/sdk-runtime.json"),
            serde_json::to_vec(&newer).unwrap(),
        )
        .unwrap();
        assert_eq!(selected_root_in(dir.path(), &bundled).unwrap(), bundled);
    }
}

#[tauri::command]
pub async fn install_sdk_runtime_update(
    app: AppHandle,
    gateway: State<'_, crate::qoder_gateway::QoderGateway>,
    component_id: String,
    expected_version: String,
) -> Result<RuntimeStatus, String> {
    if !IDS.contains(&component_id.as_str()) {
        return Err("未知 SDK 组件".into());
    }
    let _install = INSTALL
        .try_lock()
        .map_err(|_| "SDK 组件正在更新，请等待本次完成")?;
    let verified = LATEST.lock().await.clone().ok_or("请先检查 SDK 更新")?;
    let manifest = verify_manifest(&verified.raw, &verified.signature)?;
    if manifest.info.version != expected_version {
        return Err("SDK 更新版本已变化，请重新检查".into());
    }
    let current = read_info(&gateway.sidecar_root().await?)?;
    if manifest.info.generation <= current.generation {
        return Err("该 SDK 组件包已经安装或版本较旧，未覆盖".into());
    }
    let directory = runtime_dir(&app)?;
    std::fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
    let temporary = tempfile::Builder::new()
        .prefix("download-")
        .tempdir_in(&directory)
        .map_err(|e| e.to_string())?;
    let archive = temporary.path().join("runtime.zip");
    let client = crate::proxy::http_client::get_for_url(&manifest.download_url);
    let mut response = client
        .get(&manifest.download_url)
        .timeout(Duration::from_secs(600))
        .send()
        .await
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?;
    let mut output = tokio::fs::File::create(&archive)
        .await
        .map_err(|e| e.to_string())?;
    let mut size = 0u64;
    while let Some(chunk) = response.chunk().await.map_err(|e| e.to_string())? {
        size += chunk.len() as u64;
        if size > manifest.bytes {
            return Err("SDK 更新包大小不符，未安装".into());
        }
        output.write_all(&chunk).await.map_err(|e| e.to_string())?;
    }
    output.flush().await.map_err(|e| e.to_string())?;
    drop(output);
    let staged = temporary.path().join("staged");
    tokio::task::spawn_blocking(move || -> Result<(), String> {
        install_archive(&directory, &archive, &staged, &verified)?;
        drop(temporary);
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())??;
    status(&gateway).await
}
