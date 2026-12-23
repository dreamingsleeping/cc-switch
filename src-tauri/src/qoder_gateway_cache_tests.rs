use super::*;
use std::io::{Cursor, Write};
use zip::write::SimpleFileOptions;

fn sdk_archive() -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for name in [
        "scripts/start_qoder_sdk_gateway.ps1",
        "scripts/codebuddy_sdk_login.mjs",
        "runtime/node-tools/node_modules/node/bin/node.exe",
        "runtime/audit-tools/node_modules/bun/bin/bun.exe",
        "config/model-integration-codebuddy-sdk.json",
        "config/sdk-runtime.json",
    ] {
        writer.start_file(name, SimpleFileOptions::default()).unwrap();
        writer.write_all(b"fixture-only").unwrap();
    }
    writer.finish().unwrap().into_inner()
}

#[test]
fn matching_marker_does_not_accept_missing_login_runtime() {
    let dir = tempfile::tempdir().unwrap();
    let archive = dir.path().join("runtime.zip");
    let cache = dir.path().join("cache");
    std::fs::write(&archive, sdk_archive()).unwrap();
    extract_sidecar_if_needed(&archive, &cache).unwrap();
    let node = cache.join("runtime/node-tools/node_modules/node/bin/node.exe");
    std::fs::remove_file(&node).unwrap();
    assert!(extract_sidecar_if_needed(&archive, &cache).is_err(), "a matching marker must not hide missing SDK files");
    assert!(cache.join("scripts/codebuddy_sdk_login.mjs").is_file());
}

#[test]
fn failed_extraction_preserves_previously_ready_runtime() {
    let dir = tempfile::tempdir().unwrap();
    let archive = dir.path().join("runtime.zip");
    let cache = dir.path().join("cache");
    std::fs::write(&archive, sdk_archive()).unwrap();
    extract_sidecar_if_needed(&archive, &cache).unwrap();
    let old_marker = std::fs::read(cache.join(".archive.sha256")).unwrap();
    let mut bad = zip::ZipWriter::new(Cursor::new(Vec::new()));
    bad.start_file("../escape", SimpleFileOptions::default()).unwrap();
    bad.write_all(b"bad").unwrap();
    std::fs::write(&archive, bad.finish().unwrap().into_inner()).unwrap();
    assert!(extract_sidecar_if_needed(&archive, &cache).is_err());
    assert!(cache.join("runtime/node-tools/node_modules/node/bin/node.exe").is_file(), "failed preparation must not delete the ready SDK");
    assert_eq!(std::fs::read(cache.join(".archive.sha256")).unwrap(), old_marker);
}

#[test]
fn simultaneous_preparation_uses_one_complete_version_directory() {
    let dir = tempfile::tempdir().unwrap();
    let archive = dir.path().join("runtime.zip");
    std::fs::write(&archive, sdk_archive()).unwrap();
    let old = dir.path().join("sidecar");
    std::fs::create_dir_all(&old).unwrap();
    std::fs::write(old.join("previous-runtime"), b"preserve").unwrap();
    let barrier = std::sync::Arc::new(std::sync::Barrier::new(3));
    let roots = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..3).map(|_| {
            let barrier = barrier.clone(); let archive = &archive; let state = dir.path();
            scope.spawn(move || { barrier.wait(); prepare_bundled_runtime(archive, state).unwrap() })
        }).collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect::<Vec<_>>()
    });
    assert!(roots.iter().all(|root| root == &roots[0]));
    assert!(roots[0].join("runtime/node-tools/node_modules/node/bin/node.exe").is_file());
    assert!(roots[0].join("scripts/codebuddy_sdk_login.mjs").is_file());
    assert_eq!(std::fs::read(old.join("previous-runtime")).unwrap(), b"preserve");
}

#[test]
fn incomplete_package_is_not_published_as_a_ready_runtime() {
    let dir = tempfile::tempdir().unwrap();
    let archive = dir.path().join("runtime.zip");
    let cache = dir.path().join("cache");
    let mut partial = zip::ZipWriter::new(Cursor::new(Vec::new()));
    partial.start_file("scripts/start_qoder_sdk_gateway.ps1", SimpleFileOptions::default()).unwrap();
    partial.write_all(b"launcher-only").unwrap();
    std::fs::write(&archive, partial.finish().unwrap().into_inner()).unwrap();
    assert_eq!(extract_sidecar_if_needed(&archive, &cache).unwrap_err(), "QODER_SDK_GATEWAY_ARCHIVE_COMPONENTS_MISSING");
    assert!(!cache.exists());
}
