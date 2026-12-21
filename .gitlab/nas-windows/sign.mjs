import { createReadStream, createWriteStream, statSync } from 'node:fs';
import { mkdir, readFile } from 'node:fs/promises';
import { Readable } from 'node:stream';
import { pipeline } from 'node:stream/promises';
import { spawnSync } from 'node:child_process';
import path from 'node:path';
const env = process.env;
if (!env.TAURI_SIGNING_PRIVATE_KEY) throw new Error('Protected signing credential unavailable');
const pkg = JSON.parse(await readFile('package.json', 'utf8'));
const project = `${env.CI_API_V4_URL}/projects/${env.CI_PROJECT_ID}/packages/generic/ccswitch-nas-candidate/pipeline-${env.CI_PIPELINE_ID}`;
const directory = 'nas-candidate';
await mkdir(directory, { recursive: true });
for (const name of [`CC-Switch_${pkg.version}_x64_en-US.msi`, 'cc-switch.exe']) {
  const file = path.join(directory, name);
  const url = `${project}/${encodeURIComponent(name)}`;
  const response = await fetch(url, { headers: { 'JOB-TOKEN': env.CI_JOB_TOKEN } });
  if (!response.ok) throw new Error(`Candidate download HTTP ${response.status}`);
  await pipeline(Readable.fromWeb(response.body), createWriteStream(file));
  const signed = spawnSync('node', ['/ci-tools/tauri-cli/tauri.js', 'signer', 'sign', file], { stdio: 'inherit', env: {...env, TAURI_SIGNING_PRIVATE_KEY_PASSWORD: env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD || ''} });
  if (signed.status !== 0) throw new Error('Tauri signing failed');
  const sig = file + '.sig';
  const upload = await fetch(url + '.sig', { method: 'PUT', headers: { 'JOB-TOKEN': env.CI_JOB_TOKEN, 'Content-Type': 'application/octet-stream', 'Content-Length': String(statSync(sig).size) }, body: createReadStream(sig), duplex: 'half' });
  if (upload.status !== 201) throw new Error(`Signature upload HTTP ${upload.status}`);
  console.log(`Signed ${name}`);
}
