import { createReadStream, statSync } from 'node:fs';
import { readFile, writeFile, unlink, rmdir } from 'node:fs/promises';
import { createHash } from 'node:crypto';
import { spawnSync } from 'node:child_process';
import path from 'node:path';
const env = process.env;
if (!env.TAURI_SIGNING_PRIVATE_KEY) throw new Error('Protected signing credential unavailable');
const pkg = JSON.parse(await readFile('package.json', 'utf8'));
const manifest = JSON.parse(await readFile('nas-package-manifest.json', 'utf8'));
if (manifest.source_sha !== env.CI_COMMIT_SHA || manifest.pipeline_id !== env.CI_PIPELINE_ID) throw new Error('Package manifest does not match this pipeline');
const project = `${env.CI_API_V4_URL}/projects/${env.CI_PROJECT_ID}/packages/generic/ccswitch-nas-candidate/pipeline-${env.CI_PIPELINE_ID}`;
const directory = `/work/cache/candidates/pipeline-${env.CI_PIPELINE_ID}`;
const names = [`CC-Switch_${pkg.version}_x64_en-US.msi`, 'cc-switch.exe'];
const cfg = JSON.parse(await readFile('src-tauri/tauri.conf.json', 'utf8'));
const publicKey = path.join(env.CI_PROJECT_DIR, 'updater.pub');
await writeFile(publicKey, Buffer.from(cfg.plugins.updater.pubkey, 'base64'));
const hash = async file => { const h = createHash('sha256'); for await (const b of createReadStream(file)) h.update(b); return h.digest('hex'); };
const files = {};
for (const name of names) {
  const file = path.join(directory, name);
  if (await hash(file) !== manifest.files[name]) throw new Error(`Local artifact hash mismatch: ${name}`);
  const signed = spawnSync('node', ['/ci-tools/tauri-cli/tauri.js', 'signer', 'sign', '--app-version', pkg.version, file], {stdio:'inherit', env:{...env, TAURI_SIGNING_PRIVATE_KEY_PASSWORD:env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD || ''}});
  if (signed.status !== 0) throw new Error('Tauri signing failed');
  const sig = file + '.sig';
  const decoded = path.join(env.CI_PROJECT_DIR, name + '.minisig');
  await writeFile(decoded, Buffer.from(await readFile(sig, 'utf8'), 'base64'));
  const verified = spawnSync('minisign', ['-Vm', file, '-x', decoded, '-p', publicKey], {stdio:'inherit'});
  if (verified.status !== 0) throw new Error('Independent signature verification failed');
  files[name] = await hash(file);
  files[name + '.sig'] = await hash(sig);
}
async function upload(file) {
  const name = path.basename(file);
  const endpoint = `${project}/${encodeURIComponent(name)}`;
  const response = await fetch(endpoint,{method:'PUT',headers:{'JOB-TOKEN':env.CI_JOB_TOKEN,'Content-Type':'application/octet-stream','Content-Length':String(statSync(file).size)},body:createReadStream(file),duplex:'half'});
  if (response.status !== 201) throw new Error(`Package upload HTTP ${response.status}: ${name}`);
  console.log(`Verified and uploaded ${name}`);
}
for (const name of names) { await upload(path.join(directory,name)); await upload(path.join(directory,name+'.sig')); }
const report = {source_sha: env.CI_COMMIT_SHA, version: pkg.version, pipeline: env.CI_PIPELINE_URL, package_version: `pipeline-${env.CI_PIPELINE_ID}`, files, status:'signed-candidate', native_windows_ice_validation_required_before_release:true};
await writeFile('nas-candidate-report.json',JSON.stringify(report,null,2)+'\n');
await upload(path.resolve('nas-candidate-report.json'));
console.log(JSON.stringify(report,null,2));
// Keep failed-job inputs available for retry; release only this job's verified local spool after publication.
for (const name of names) { await unlink(path.join(directory,name)); await unlink(path.join(directory,name+'.sig')); }
await rmdir(directory);
