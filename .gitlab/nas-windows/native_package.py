"""One Windows packaging job; never compiles Rust, installs the app or loads a signing key."""
from pathlib import Path
import hashlib
import json
import os
import re
import shutil
import subprocess
import time
import urllib.request
from xml.sax.saxutils import escape


def digest(path):
    with Path(path).open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def checked_tool(value, expected_hash):
    path=Path(value)
    if not path.is_absolute() or not path.is_file() or digest(path)!=expected_hash:
        raise ValueError('Native tool differs from the reviewed toolchain')
    return str(path.resolve())


def main():
    if os.name != 'nt' or os.environ.get('TAURI_SIGNING_PRIVATE_KEY'):
        raise RuntimeError('Native package requires Windows and must not receive the signing key')
    env = os.environ.copy()
    source = Path(env['CI_PROJECT_DIR']).resolve()
    sha, pipeline = env['CI_COMMIT_SHA'], env['CI_PIPELINE_ID']
    assert re.fullmatch('[a-f0-9]{40}',sha) and pipeline.isdigit() and env['CI_PROJECT_ID']=='473'
    assert subprocess.check_output(['git','rev-parse','HEAD'],cwd=source).decode().strip()==sha
    assert (source/'nas-build/source-sha.txt').read_text().strip()==sha
    version=json.loads((source/'package.json').read_text(encoding='utf-8'))['version']
    assert re.fullmatch(r'[0-9]+\.[0-9]+\.[0-9]+',version)
    pin=json.loads((source/'.gitlab/nas-windows/sidecar-input.json').read_text())
    assert pin['application_version']==version and re.fullmatch('[a-f0-9]{64}',pin['sha256']) and re.fullmatch(r'[0-9]+\.[0-9]+\.[0-9]+-r[0-9]+',pin['version'])
    raw=source/'nas-build/cc-switch.exe'
    raw_sha=digest(raw);assert raw_sha==(source/'nas-build/exe.sha256').read_text().split()[0]
    cache=Path(env['NAS_NATIVE_CACHE']).resolve()
    directory=cache/('pipeline-'+pipeline);directory.mkdir(parents=True,exist_ok=True)
    node, python, cli=env['NAS_NATIVE_NODE'],env['NAS_NATIVE_PYTHON'],env['NAS_NATIVE_TAURI_CLI']
    tools=json.loads((source/'.gitlab/nas-windows/native-toolchain.json').read_text())
    node=checked_tool(node,tools['node_sha256']);cli=checked_tool(cli,tools['cli_sha256'])
    checked_tool(Path(cli).parent.parent/'cli-win32-x64-msvc/cli.win32-x64-msvc.node',tools['binding_sha256'])
    inputs={'source':sha,'version':version,'raw_exe_sha256':raw_sha,'sdk_sha256':pin['sha256'],'cli':tools['cli_version'],'node':tools['node_version']}
    sdk_cache=cache/'sidecars'/(pin['sha256']+'.zip');sdk_cache.parent.mkdir(parents=True,exist_ok=True)
    phase=[]
    def run(name,args):
        started=time.monotonic()
        subprocess.run([str(x) for x in args],cwd=source,env=env,check=True)
        seconds=time.monotonic()-started;phase.append({'name':name,'seconds':seconds})
        print(f'NAS_PHASE_END name={name} seconds={seconds:.3f} exit=0',flush=True)
        (source/'nas-native-phases.json').write_text(json.dumps(phase,indent=2))
    if not sdk_cache.is_file() or digest(sdk_cache)!=pin['sha256']:
        import truststore
        truststore.inject_into_ssl()
        api='https://run7station.tailbbc31d.ts.net:24443/api/v4'
        url=f'{api}/projects/473/packages/generic/runqu-build-inputs/{pin["version"]}/qoder-sidecar.zip'
        request=urllib.request.Request(url,headers={'JOB-TOKEN':env['CI_JOB_TOKEN']})
        temporary=sdk_cache.with_suffix('.download')
        started=time.monotonic()
        with urllib.request.urlopen(request,timeout=300) as response,temporary.open('wb') as output:shutil.copyfileobj(response,output,1024*1024)
        assert digest(temporary)==pin['sha256'],'Downloaded SDK differs from pinned input'
        temporary.replace(sdk_cache)
        print(f'NAS_TRANSFER downloaded name=qoder-sidecar.zip bytes={sdk_cache.stat().st_size} seconds={time.monotonic()-started:.3f}',flush=True)
    else:
        print('NAS_SIDECAR_CACHE hit',flush=True)
    name=f'CC-Switch_{version}_x64_en-US.msi';msi=directory/name
    cached=directory/'bundle-input.json'
    for group,origin in [('frontend',source/'nas-licenses/frontend'),('rust',source/'nas-build/licenses-rust')]:
        shutil.copytree(origin,source/'src-tauri/distribution-licenses'/group,dirs_exist_ok=True)
    run('native.sdk_notices',[python,source/'.gitlab/nas-windows/collect_licenses.py',sdk_cache,source/'src-tauri/distribution-licenses/sdk'])
    if cached.is_file() and msi.is_file():
        record=json.loads(cached.read_text())
        assert record['inputs']==inputs and record['msi_sha256']==digest(msi),'Native cache differs from this pipeline input'
        print('NAS_NATIVE_PACKAGE_CACHE hit',flush=True)
    else:
        print('NAS_NATIVE_PACKAGE_CACHE miss',flush=True)
        target=source/'src-tauri/target/x86_64-pc-windows-msvc/release';target.mkdir(parents=True,exist_ok=True)
        shutil.copyfile(raw,target/'cc-switch.exe')
        shutil.copyfile(sdk_cache,source/'src-tauri/qoder-sidecar.zip')
        template=re.search(r"\$wxsTemplate = @'\n(.*?)\n'@",(source/'scripts/stage-qoder-sidecar.ps1').read_text(encoding='utf-8-sig'),re.S)
        assert template,'Reviewed WiX sidecar template missing'
        (source/'src-tauri/wix/qoder-sidecar.generated.wxs').write_text(template.group(1).replace('__SOURCE__',escape(str(source/'src-tauri/qoder-sidecar.zip'))),encoding='utf-8')
        run('native.stage_notices',[node,source/'scripts/stage-distribution-licenses.mjs'])
        env['CARGO_TARGET_DIR']=str(source/'src-tauri/target')
        env['CARGO_NET_OFFLINE']='true'
        run('native.bundle',[node,cli,'bundle','--target','x86_64-pc-windows-msvc','--bundles','msi','--no-sign'])
        built=target/'bundle/msi'/f'CC Switch_{version}_x64_en-US.msi'
        shutil.copyfile(built,msi)
        cached.write_text(json.dumps({'inputs':inputs,'msi_sha256':digest(msi)},indent=2))
    # Always validate again on a retry, even when the immutable MSI is reused.
    run('native.ice_and_payload',['powershell.exe','-NoProfile','-ExecutionPolicy','Bypass','-File',source/'.gitlab/nas-windows/native_validate.ps1','-Msi',msi,'-RawExe',raw,'-ExpectedSdk',pin['sha256'],'-Output',directory])
    validation=json.loads((source/'nas-native-validation.json').read_text(encoding='utf-8-sig'))
    assert validation['msi_sha256']==digest(msi)
    manifest={'source_sha':sha,'pipeline_id':pipeline,'storage':'generic-native','files':{name:validation['msi_sha256']}}
    (source/'nas-package-manifest.json').write_text(json.dumps(manifest,indent=2))
    (source/'nas-license-verification.json').write_text(json.dumps(validation['licenses'],indent=2))
    (source/'nas-msi-properties.txt').write_text(f'ProductVersion\t{version}\nUpgradeCode\t{validation["upgrade_code"]}\n')
    env['NAS_GITLAB_API']='https://run7station.tailbbc31d.ts.net:24443/api/v4'
    env['NODE_USE_SYSTEM_CA']='1'
    run('native.upload_unsigned',[node,source/'.gitlab/nas-windows/native_upload.mjs',msi])
    print('Native package and full validation completed; signing remains on NAS',flush=True)


if __name__=='__main__':
    main()
