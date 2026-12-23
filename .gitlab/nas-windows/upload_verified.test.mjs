import {test} from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp,writeFile,readFile,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import path from 'node:path';
import {createHash} from 'node:crypto';
import {packageFiles,uploadVerified,nativeReceiptHash} from './upload_verified.mjs';
const api='https://run7station.tailbbc31d.ts.net:24443/api/v4';
const endpoint=api+'/projects/473/packages/generic/ccswitch-nas-candidate/pipeline-10';

test('matching remote hash skips upload; different remote bytes cannot be overwritten', async () => {
  const root=await mkdtemp(path.join(tmpdir(),'nas-upload-'));
  const file=path.join(root,'CC-Switch_4.0.80_x64_en-US.msi'), bytes=Buffer.from('fixture installer');
  const sha=createHash('sha256').update(bytes).digest('hex');await writeFile(file,bytes);
  const original=globalThis.fetch;globalThis.fetch=()=>{throw new Error('Unexpected transfer');};
  try {
    await uploadVerified(file,sha,endpoint,'fixture-token',[{file_name:'CC-Switch_4.0.80_x64_en-US.msi',size:bytes.length,file_sha256:sha}],'4.0.80');
    await assert.rejects(uploadVerified(file,sha,endpoint,'fixture-token',[{file_name:'CC-Switch_4.0.80_x64_en-US.msi',size:bytes.length,file_sha256:'different'}],'4.0.80'),/differs/);
    await assert.rejects(uploadVerified(file,sha,'https://fixture.invalid/package','fixture-token',[],'4.0.80'),/Unapproved/);
    await assert.rejects(packageFiles('https://fixture.invalid/api/v4',473,'pipeline-10','fixture-token'),/Unapproved/);
  } finally {globalThis.fetch=original;await rm(root,{recursive:true});}
});

test('failed upload keeps its input and does not retry implicitly', async () => {
  const root=await mkdtemp(path.join(tmpdir(),'nas-upload-'));const file=path.join(root,'CC-Switch_4.0.80_x64_en-US.msi');await writeFile(file,'fixture');
  const original=globalThis.fetch;let calls=0;globalThis.fetch=async()=>{calls++;return new Response('',{status:500});};
  try {
    await assert.rejects(uploadVerified(file,'sha',endpoint,'fixture-token',[],'4.0.80'),/HTTP 500/);
    assert.equal(calls,1);assert.equal(await readFile(file,'utf8'),'fixture');
  } finally {globalThis.fetch=original;await rm(root,{recursive:true});}
});

test('lookup scopes exact package and version and fails on unreadable metadata', async () => {
  const original=globalThis.fetch;const requests=[];
  globalThis.fetch=async url=>{requests.push(String(url));return Response.json(requests.length===1?[{id:1,name:'ccswitch-nas-candidate',version:'pipeline-10'},{id:2,name:'other',version:'pipeline-10'}]:[{file_name:'CC-Switch_4.0.80_x64_en-US.msi',file_sha256:'sha',size:3}]);};
  try {
    assert.equal((await packageFiles(api,473,'pipeline-10','fixture-token')).length,1);
    assert.equal(requests.length,2);assert.match(requests[1],/\/packages\/1\/package_files/);
    globalThis.fetch=async()=>new Response('',{status:403});
    await assert.rejects(packageFiles(api,473,'pipeline-10','fixture-token'),/HTTP 403/);
  } finally {globalThis.fetch=original;}
});

test('native receipt must bind source, MSI, SDK, full ICE and all license groups',()=>{
  const row={source_sha:'source',pipeline_id:'10',version:'4.0.80',msi_sha256:'msi',sidecar_sha256:'sdk',embedded_exe_sha256:'a'.repeat(64),native_ice_passed:true,installed:false,upgrade_code:'{55F90CA4-617A-5350-A7CF-F6F24252866B}',licenses:{main_license_files:3,runtime_notices_match_source:true,dependencies:{frontend:1,rust:1,sdk:1}}};
  assert.equal(nativeReceiptHash(row,'source','10','4.0.80','msi','sdk'),'a'.repeat(64));
  for(const change of [{source_sha:'other'},{msi_sha256:'other'},{sidecar_sha256:'other'},{native_ice_passed:false},{installed:true},{licenses:{...row.licenses,dependencies:{frontend:1,rust:1,sdk:0}}}]) {
    assert.throws(()=>nativeReceiptHash({...row,...change},'source','10','4.0.80','msi','sdk'),/does not match/);
  }
});
