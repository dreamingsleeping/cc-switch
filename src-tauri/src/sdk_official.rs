//! 官方 SDK 更新：按各自 npm 最新版本判断，不要求本项目预发布兼容包。
use crate::sdk_runtime::Component;
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha512};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    time::Duration,
};
use tauri::{AppHandle, Manager};
use tokio::io::AsyncWriteExt;

pub const PACKAGES: [(&str, &str); 4] = [
    ("qoder-cn", "@qodercn-ai/qodercn-agent-sdk"),
    ("qoder-global", "@qoder-ai/qoder-agent-sdk"),
    ("codebuddy-cn", "@tencent-ai/agent-sdk"),
    ("codebuddy-global", "@tencent-ai/agent-sdk"),
];
static LATEST: tokio::sync::Mutex<Vec<OfficialVersion>> = tokio::sync::Mutex::const_new(Vec::new());
static INSTALL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
const CODEBUDDY_IDS: [&str; 2] = ["codebuddy-cn", "codebuddy-global"];

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OfficialVersion {
    pub id: String,
    pub package_name: String,
    pub version: String,
    pub integrity: String,
    pub tarball: String,
    pub cli_version: String,
}

#[derive(Default, Deserialize, Serialize)]
struct Selections {
    schema: String,
    installations: BTreeMap<String, Value>,
}

impl Selections {
    fn share_codebuddy_installation(&mut self) {
        let record = CODEBUDDY_IDS
            .into_iter()
            .filter_map(|id| {
                let record = self.installations.get(id)?;
                let version = semver::Version::parse(record["version"].as_str()?).ok()?;
                Some((version, record))
            })
            .max_by(|(left, _), (right, _)| left.cmp(right))
            .map(|(_, record)| record.clone());
        if let Some(record) = record {
            for id in CODEBUDDY_IDS {
                let mut alias = record.clone();
                alias["id"] = Value::String(id.into());
                self.installations.insert(id.into(), alias);
            }
        }
    }
}

pub fn newer(latest: &str, current: &str) -> bool {
    match (
        semver::Version::parse(latest),
        semver::Version::parse(current),
    ) {
        (Ok(a), Ok(b)) => a > b,
        _ => false,
    }
}

fn directory(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_local_data_dir()
        .map(|p| p.join("qoder-gateway/official-sdks"))
        .map_err(|e| e.to_string())
}

fn read_selections(dir: &Path) -> Result<Selections, String> {
    let file = dir.join("selected.json");
    if !file.exists() {
        return Ok(Selections {
            schema: "ccswitch-official-sdks/v1".into(),
            ..Default::default()
        });
    }
    let mut state: Selections =
        serde_json::from_slice(&std::fs::read(file).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    if state.schema != "ccswitch-official-sdks/v1" {
        return Err("官方 SDK 选择记录无效".into());
    }
    for (id, r) in &state.installations {
        let expected = PACKAGES
            .iter()
            .find(|(key, _)| key == id)
            .ok_or("未知 SDK 项目")?
            .1;
        let folder = r["directory"].as_str().ok_or("SDK 安装目录缺失")?;
        if r["id"] != id.as_str()
            || r["packageName"] != expected
            || folder.len() != 32
            || !folder.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err("官方 SDK 安装身份无效".into());
        }
    }
    // Keep regional runtime IDs, but use one official package directory for both.
    state.share_codebuddy_installation();
    Ok(state)
}

fn merge(state: &Selections, base: &[Component]) -> Vec<Component> {
    base.iter()
        .map(|c| {
            let r = state.installations.get(&c.id);
            if let Some(r) = r.filter(|r| newer(r["version"].as_str().unwrap_or(""), &c.version)) {
                Component {
                    id: c.id.clone(),
                    version: r["version"].as_str().unwrap().into(),
                    cli_version: r["cliVersion"].as_str().unwrap_or("").into(),
                }
            } else {
                c.clone()
            }
        })
        .collect()
}

pub fn installed(app: &AppHandle, base: &[Component]) -> Result<Vec<Component>, String> {
    Ok(merge(&read_selections(&directory(app)?)?, base))
}

pub fn snapshot(app: &AppHandle, base: &[Component]) -> Result<(PathBuf, Vec<Component>), String> {
    let dir = directory(app)?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut state = read_selections(&dir)?;
    state.installations.retain(|id, r| {
        base.iter()
            .find(|c| &c.id == id)
            .is_some_and(|c| newer(r["version"].as_str().unwrap_or(""), &c.version))
    });
    let components = merge(&state, base);
    let file = dir.join(format!("selection-{}.json", uuid::Uuid::new_v4().simple()));
    std::fs::write(
        &file,
        serde_json::to_vec(&state).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Ok((file, components))
}

pub async fn latest_components() -> Option<Vec<Component>> {
    let cache = LATEST.lock().await;
    if cache.is_empty() {
        return None;
    }
    Some(
        cache
            .iter()
            .map(|m| Component {
                id: m.id.clone(),
                version: m.version.clone(),
                cli_version: m.cli_version.clone(),
            })
            .collect(),
    )
}

fn parse_metadata(id: &str, package: &str, value: &Value) -> Result<OfficialVersion, String> {
    let version = value["version"].as_str().ok_or("官方 SDK 版本缺失")?;
    semver::Version::parse(version).map_err(|_| "官方 SDK 版本格式无效")?;
    let tarball = value["dist"]["tarball"]
        .as_str()
        .ok_or("官方 SDK 下载地址缺失")?;
    let integrity = value["dist"]["integrity"]
        .as_str()
        .ok_or("官方 SDK 完整性字段缺失")?;
    if value["name"] != package
        || !tarball.starts_with(&format!("https://registry.npmjs.org/{package}/-/"))
        || !integrity.starts_with("sha512-")
    {
        return Err("SDK 官方来源或完整性信息无效".into());
    }
    Ok(OfficialVersion {
        id: id.into(),
        package_name: package.into(),
        version: version.into(),
        tarball: tarball.into(),
        integrity: integrity.into(),
        cli_version: value["qoderCliVersion"].as_str().unwrap_or("").into(),
    })
}

pub async fn check() -> Result<(), String> {
    let mut packages = BTreeMap::<String, Value>::new();
    let mut found = Vec::new();
    for (id, package) in PACKAGES {
        if !packages.contains_key(package) {
            let url = format!(
                "https://registry.npmjs.org/{}/latest",
                package.replace('/', "%2f")
            );
            let v = crate::proxy::http_client::get_for_url(&url)
                .get(&url)
                .timeout(Duration::from_secs(30))
                .send()
                .await
                .map_err(|e| format!("官方 SDK 检查失败：{e}"))?
                .error_for_status()
                .map_err(|e| e.to_string())?
                .json::<Value>()
                .await
                .map_err(|e| e.to_string())?;
            packages.insert(package.into(), v);
        }
        found.push(parse_metadata(id, package, &packages[package])?);
    }
    *LATEST.lock().await = found;
    Ok(())
}

pub async fn install(
    app: &AppHandle,
    base: &Path,
    current: &[Component],
    id: &str,
    expected: &str,
) -> Result<(), String> {
    let _guard = INSTALL.try_lock().map_err(|_| "SDK 正在更新，请等待完成")?;
    let selected = LATEST
        .lock()
        .await
        .iter()
        .find(|r| r.id == id)
        .cloned()
        .ok_or("请先检查官方 SDK 更新")?;
    let existing = current
        .iter()
        .find(|c| c.id == id)
        .ok_or("SDK 当前版本未就绪")?;
    if selected.version != expected || !newer(&selected.version, &existing.version) {
        return Err("官方 SDK 版本已变化或没有新版本，请重新检查".into());
    }
    let dir = directory(app)?;
    let installs = dir.join("installations");
    std::fs::create_dir_all(&installs).map_err(|e| e.to_string())?;
    let folder = uuid::Uuid::new_v4().simple().to_string();
    let target = installs.join(&folder);
    std::fs::create_dir(&target).map_err(|e| e.to_string())?;
    let metadata = target.join("metadata.json");
    std::fs::write(
        &metadata,
        serde_json::to_vec(&selected).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let mut response = crate::proxy::http_client::get_for_url(&selected.tarball)
        .get(&selected.tarball)
        .timeout(Duration::from_secs(600))
        .send()
        .await
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?;
    let mut output = tokio::fs::File::create(target.join("source.tgz"))
        .await
        .map_err(|e| e.to_string())?;
    let mut hash = Sha512::new();
    while let Some(chunk) = response.chunk().await.map_err(|e| e.to_string())? {
        hash.update(&chunk);
        output.write_all(&chunk).await.map_err(|e| e.to_string())?;
    }
    output.flush().await.map_err(|e| e.to_string())?;
    drop(output);
    let integrity = format!(
        "sha512-{}",
        base64::engine::general_purpose::STANDARD.encode(hash.finalize())
    );
    if integrity != selected.integrity {
        return Err("SDK 官方完整性校验失败，未选择新版".into());
    }
    let mut command = tokio::process::Command::new(
        base.join("runtime/node-tools/node_modules/node/bin/node.exe"),
    );
    command
        .arg(base.join("scripts/install_official_sdk.mjs"))
        .arg(base)
        .arg(&target)
        .arg(&metadata)
        .arg(id)
        .current_dir(base)
        .kill_on_drop(true);
    #[cfg(target_os = "windows")]
    {
        command.creation_flags(0x0800_0000);
    }
    if let Some(proxy) = crate::proxy::http_client::get_current_proxy_url() {
        command.env("HTTPS_PROXY", &proxy).env("HTTP_PROXY", &proxy);
    }
    let result = tokio::time::timeout(Duration::from_secs(900), command.output())
        .await
        .map_err(|_| "SDK 安装超时，未选择新版")?
        .map_err(|e| e.to_string())?;
    if !result.status.success() {
        let stderr=String::from_utf8_lossy(&result.stderr);
        let code=regex::Regex::new(r"OFFICIAL_SDK_[A-Z0-9_]+").unwrap().find(&stderr).map(|m|m.as_str()).unwrap_or("OFFICIAL_SDK_INSTALL_FAILED");
        return Err(format!("官方 SDK 安装或接口检查失败（{code}），原版本保留；请查看本次安装记录"));
    }
    let record: Value = serde_json::from_slice(
        &std::fs::read(target.join("record.json")).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    if record["id"] != id
        || record["version"] != selected.version
        || record["integrity"] != selected.integrity
        || record["directory"] != folder
    {
        return Err("SDK 安装回执不匹配，未选择新版".into());
    }
    let mut state = read_selections(&dir)?;
    state.installations.insert(id.into(), record);
    if CODEBUDDY_IDS.contains(&id) {
        state.share_codebuddy_installation();
    }
    let mut file = tempfile::NamedTempFile::new_in(&dir).map_err(|e| e.to_string())?;
    std::io::Write::write_all(
        &mut file,
        &serde_json::to_vec(&state).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    file.persist(dir.join("selected.json"))
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_codebuddy_reuses_newest_legacy_installation_in_both_regions() {
        let dir = tempfile::tempdir().unwrap();
        let catalog = serde_json::json!({
            "schema": "ccswitch-official-sdks/v1",
            "installations": {
                "codebuddy-cn": {"id": "codebuddy-cn", "packageName": "@tencent-ai/agent-sdk",
                    "directory": "a".repeat(32), "version": "0.3.321", "cliVersion": "2.191.9"},
                "codebuddy-global": {"id": "codebuddy-global", "packageName": "@tencent-ai/agent-sdk",
                    "directory": "b".repeat(32), "version": "0.3.318", "cliVersion": "2.191.6"},
            }
        });
        let selected = dir.path().join("selected.json");
        std::fs::write(&selected, serde_json::to_vec(&catalog).unwrap()).unwrap();
        let mut state = read_selections(dir.path()).unwrap();
        for id in CODEBUDDY_IDS {
            let record = &state.installations[id];
            assert_eq!(record["id"], id);
            assert_eq!(record["directory"], "a".repeat(32));
            assert_eq!(record["version"], "0.3.321");
        }
        assert_eq!(std::fs::read(&selected).unwrap(), serde_json::to_vec(&catalog).unwrap());

        let mut one_region = catalog.clone();
        one_region["installations"].as_object_mut().unwrap().remove("codebuddy-global");
        std::fs::write(&selected, serde_json::to_vec(&one_region).unwrap()).unwrap();
        let one_region_state = read_selections(dir.path()).unwrap();
        assert_eq!(one_region_state.installations, state.installations);

        let mut next = state.installations["codebuddy-global"].clone();
        next["version"] = "0.3.322".into();
        next["directory"] = "c".repeat(32).into();
        state.installations.insert("codebuddy-global".into(), next);
        state.share_codebuddy_installation();
        assert_eq!(state.installations["codebuddy-cn"]["version"], "0.3.322");
        assert_eq!(state.installations["codebuddy-cn"]["directory"], "c".repeat(32));

        state.installations.get_mut("codebuddy-cn").unwrap()["version"] = Value::Null;
        state.share_codebuddy_installation();
        assert_eq!(state.installations["codebuddy-cn"]["version"], "0.3.322");
    }

    #[test]
    fn official_versions_are_independent_of_compatibility_bundle_generation() {
        assert!(newer("0.3.319", "0.3.318"));
        assert!(!newer("0.3.318", "0.3.318"));
        assert!(!newer("0.3.317", "0.3.318"));
        assert!(!newer("1.0.0-beta.1", "1.0.0"));
    }
    #[test]
    fn registry_metadata_rejects_wrong_package_or_download_origin() {
        let mut value = serde_json::json!({"name":"@tencent-ai/agent-sdk","version":"0.3.319","dist":{"integrity":"sha512-Zg==","tarball":"https://registry.npmjs.org/@tencent-ai/agent-sdk/-/agent-sdk-0.3.319.tgz"}});
        assert!(parse_metadata("codebuddy-global", "@tencent-ai/agent-sdk", &value).is_ok());
        value["dist"]["tarball"] = "https://example.com/sdk.tgz".into();
        assert!(parse_metadata("codebuddy-global", "@tencent-ai/agent-sdk", &value).is_err());
    }
}
