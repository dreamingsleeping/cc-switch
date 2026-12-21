//! 已经由官方 SDK 核实身份后的保存步骤；账号地址和凭据归属不变。
use std::path::Path;
use windows_sys::Win32::Security::Credentials::{
    CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC,
};

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Identity {
    pub account: Option<String>,
    pub matches: Vec<String>,
    pub user_id: String,
}

fn write_pat(id: &str, pat: &str) -> Result<(), ()> {
    let mut target: Vec<u16> = format!("CCSwitch/QoderGateway/PAT/{id}")
        .encode_utf16()
        .chain(Some(0))
        .collect();
    let mut user: Vec<u16> = id.encode_utf16().chain(Some(0)).collect();
    let mut blob: Vec<u8> = pat.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut credential = CREDENTIALW::default();
    credential.Type = CRED_TYPE_GENERIC;
    credential.TargetName = target.as_mut_ptr();
    credential.UserName = user.as_mut_ptr();
    credential.CredentialBlob = blob.as_mut_ptr();
    credential.CredentialBlobSize = blob.len() as u32;
    credential.Persist = CRED_PERSIST_LOCAL_MACHINE;
    let saved = unsafe { CredWriteW(&credential, 0) };
    blob.fill(0);
    if saved == 0 {
        Err(())
    } else {
        Ok(())
    }
}

pub(super) fn persist(
    directory: &Path,
    region: &str,
    pat: &str,
    identity: &Identity,
    registered: &[String],
) -> Result<String, String> {
    persist_with(directory, region, pat, identity, registered, write_pat)
}

fn persist_with(
    directory: &Path,
    region: &str,
    pat: &str,
    identity: &Identity,
    registered: &[String],
    mut write: impl FnMut(&str, &str) -> Result<(), ()>,
) -> Result<String, String> {
    if identity.user_id.is_empty()
        || identity.user_id.len() > 256
        || identity.user_id.chars().any(char::is_control)
    {
        return Err("Qoder 官方用户身份无效".into());
    }
    if identity.matches.iter().any(|id| !registered.contains(id)) {
        return Err("Qoder 身份核对返回未登记账号".into());
    }
    let account = match &identity.account {
        Some(id) if identity.matches.contains(id) => id.clone(),
        None if identity.matches.is_empty() => {
            format!("{region}-{}", uuid::Uuid::new_v4().simple())
        }
        _ => return Err("Qoder 身份核对结果无效".into()),
    };
    let is_new = identity.matches.is_empty();
    let marker = directory.join(&account);
    if is_new {
        use std::io::Write;
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&marker)
            .and_then(|mut file| file.write_all(b"1"))
            .map_err(|_| "无法登记 Qoder 账号")?;
    }
    let metadata =
        serde_json::to_vec(&serde_json::json!({"region":region,"user_id":identity.user_id}))
            .map_err(|_| "无法保存已核实账号身份")?;
    let selected = [account.clone()];
    for id in if is_new {
        &selected[..]
    } else {
        &identity.matches
    } {
        if write(id, pat).is_err() {
            if is_new {
                let _ = std::fs::remove_file(&marker);
            }
            return Err("Qoder PAT 保存未全部完成，请重试；原登记与绑定保留".into());
        }
        std::fs::write(directory.join(id), &metadata)
            .map_err(|_| "令牌已保存，但账号身份登记未完成，请重试")?;
    }
    Ok(account)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::Security::Credentials::{CredDeleteW, CredFree, CredReadW};

    fn read_pat(id: &str) -> Option<String> {
        let target: Vec<u16> = format!("CCSwitch/QoderGateway/PAT/{id}")
            .encode_utf16()
            .chain(Some(0))
            .collect();
        let mut raw: *mut CREDENTIALW = std::ptr::null_mut();
        if unsafe { CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut raw) } == 0 {
            return None;
        }
        let record = unsafe { &*raw };
        let value = unsafe {
            std::slice::from_raw_parts(
                record.CredentialBlob.cast::<u16>(),
                record.CredentialBlobSize as usize / 2,
            )
        };
        let value = String::from_utf16(value).unwrap();
        unsafe { CredFree(raw.cast()) };
        Some(value)
    }
    struct Slots(Vec<String>);
    impl Slots {
        fn add(&mut self) -> String {
            let id = format!("cn-{}", uuid::Uuid::new_v4().simple());
            assert!(read_pat(&id).is_none(), "测试槽必须原先不存在");
            self.0.push(id.clone());
            id
        }
    }
    impl Drop for Slots {
        fn drop(&mut self) {
            for id in &self.0 {
                let target: Vec<u16> = format!("CCSwitch/QoderGateway/PAT/{id}")
                    .encode_utf16()
                    .chain(Some(0))
                    .collect();
                unsafe { CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) };
            }
        }
    }

    #[test]
    fn qoder_native_save_rotates_aliases_and_preserves_other_accounts() {
        let directory = tempfile::tempdir().unwrap();
        let mut slots = Slots(vec![]);
        let a = slots.add();
        let b = slots.add();
        let other = slots.add();
        for id in [&a, &b, &other] {
            write_pat(id, "synthetic-old-token").unwrap();
            std::fs::write(directory.path().join(id), b"1").unwrap();
        }
        let identity = Identity {
            account: Some(b.clone()),
            matches: vec![a.clone(), b.clone()],
            user_id: "synthetic-user".into(),
        };
        let selected = persist(
            directory.path(),
            "cn",
            "synthetic-new-token",
            &identity,
            &[a.clone(), b.clone(), other.clone()],
        )
        .unwrap();
        assert_eq!(selected, b);
        assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 3);
        for id in [&a, &b] {
            assert_eq!(read_pat(id).as_deref(), Some("synthetic-new-token"));
            let meta: serde_json::Value =
                serde_json::from_slice(&std::fs::read(directory.path().join(id)).unwrap()).unwrap();
            assert_eq!(
                meta,
                serde_json::json!({"region":"cn","user_id":"synthetic-user"})
            );
        }
        assert_eq!(read_pat(&other).as_deref(), Some("synthetic-old-token"));
        assert_eq!(std::fs::read(directory.path().join(other)).unwrap(), b"1");
    }

    #[test]
    fn qoder_new_identity_saves_to_a_new_windows_slot_only() {
        let directory = tempfile::tempdir().unwrap();
        let mut slots = Slots(vec![]);
        let identity = Identity {
            account: None,
            matches: vec![],
            user_id: "new-synthetic-user".into(),
        };
        let selected = persist_with(
            directory.path(),
            "cn",
            "synthetic-token",
            &identity,
            &[],
            |id, pat| {
                assert!(read_pat(id).is_none());
                slots.0.push(id.to_string());
                write_pat(id, pat)
            },
        )
        .unwrap();
        assert_eq!(read_pat(&selected).as_deref(), Some("synthetic-token"));
        assert!(directory.path().join(selected).exists());
    }

    #[test]
    fn qoder_partial_save_reports_failure_without_removing_old_addresses() {
        let directory = tempfile::tempdir().unwrap();
        let a = "cn-".to_owned() + &"a".repeat(32);
        let b = "cn-".to_owned() + &"b".repeat(32);
        for id in [&a, &b] {
            std::fs::write(directory.path().join(id), b"1").unwrap();
        }
        let identity = Identity {
            account: Some(b.clone()),
            matches: vec![a.clone(), b.clone()],
            user_id: "synthetic-user".into(),
        };
        let mut count = 0;
        let error = persist_with(
            directory.path(),
            "cn",
            "unused",
            &identity,
            &[a.clone(), b.clone()],
            |_, _| {
                count += 1;
                if count == 2 {
                    Err(())
                } else {
                    Ok(())
                }
            },
        )
        .unwrap_err();
        assert!(error.contains("未全部完成"));
        assert!(directory.path().join(&a).exists());
        assert_eq!(std::fs::read(directory.path().join(&b)).unwrap(), b"1");
        assert_eq!(
            persist_with(
                directory.path(),
                "cn",
                "unused",
                &identity,
                &[a, b.clone()],
                |_, _| Ok(())
            )
            .unwrap(),
            b
        );
    }
}
