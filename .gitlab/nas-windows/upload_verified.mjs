import {createReadStream, statSync} from 'node:fs';
import path from 'node:path';

export async function packageFiles(apiBase, projectId, version, token) {
  const headers = {'JOB-TOKEN': token};
  const response = await fetch(`${apiBase}/projects/${projectId}/packages?package_type=generic&package_name=ccswitch-nas-candidate&package_version=${encodeURIComponent(version)}&per_page=100`, {headers});
  if (!response.ok) throw new Error(`Cannot verify existing package metadata: HTTP ${response.status}`);
  const packages = await response.json();
  const files = [];
  for (const pkg of packages.filter(p => p.name === 'ccswitch-nas-candidate' && p.version === version)) {
    const result = await fetch(`${apiBase}/projects/${projectId}/packages/${pkg.id}/package_files?per_page=100`, {headers});
    if (!result.ok) throw new Error(`Cannot verify existing package files: HTTP ${result.status}`);
    files.push(...await result.json());
  }
  return files;
}

export function nativeReceiptHash(receipt, source, pipeline, version, msiHash, sdkHash) {
  if (receipt.source_sha!==source || receipt.pipeline_id!==pipeline || receipt.version!==version
      || receipt.msi_sha256!==msiHash || receipt.sidecar_sha256!==sdkHash
      || receipt.native_ice_passed!==true || receipt.installed!==false
      || receipt.upgrade_code!=='{55F90CA4-617A-5350-A7CF-F6F24252866B}'
      || !/^[a-f0-9]{64}$/.test(receipt.embedded_exe_sha256)
      || receipt.licenses?.main_license_files!==3 || receipt.licenses?.runtime_notices_match_source!==true
      || !['frontend','rust','sdk'].every(group=>receipt.licenses?.dependencies?.[group]>0)) {
    throw Error('Native package receipt does not match this source, SDK or validated installer');
  }
  return receipt.embedded_exe_sha256;
}

export async function uploadVerified(file, checksum, endpoint, token, knownFiles) {
  const name = path.basename(file), bytes = statSync(file).size;
  const existing = knownFiles.filter(f => f.file_name === name);
  if (existing.length) {
    if (!existing.every(f => f.file_sha256 === checksum && f.size === bytes)) {
      throw new Error(`Existing remote package differs: ${name}`);
    }
    console.log(`NAS_TRANSFER skipped name=${name} bytes=${bytes} reason=verified-remote-sha256`);
    return;
  }
  const started = performance.now();
  const stream = createReadStream(file);
  try {
    const response = await fetch(`${endpoint}/${encodeURIComponent(name)}`, {method:'PUT', headers:{'JOB-TOKEN':token,'Content-Type':'application/octet-stream','Content-Length':String(bytes)},body:stream,duplex:'half'});
    if (response.status !== 201) throw new Error(`Package upload HTTP ${response.status}: ${name}`);
  } finally { stream.destroy(); }
  console.log(`NAS_TRANSFER uploaded name=${name} bytes=${bytes} seconds=${((performance.now()-started)/1000).toFixed(3)}`);
}
