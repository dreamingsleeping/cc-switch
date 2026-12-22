/** WiX per-user资源使用HKCU KeyPath；不修改Tauri依赖或跳过原生ICE校验。 */
import fs from 'node:fs/promises';
import path from 'node:path';
import {createHash,randomUUID} from 'node:crypto';
import {fileURLToPath,pathToFileURL} from 'node:url';

const xml = value => String(value).replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/>/g,'&gt;').replace(/"/g,'&quot;').replace(/'/g,'&apos;');
const id = value => createHash('sha256').update(value).digest('hex').slice(0,32);

export async function stageDistributionLicenses(tauriRoot) {
  const config=JSON.parse(await fs.readFile(path.join(tauriRoot,'tauri.conf.json'),'utf8'));
  const resources=config.bundle.resources;
  if (!resources || Array.isArray(resources) || typeof resources !== 'object') throw Error('Resource map required');
  const files=new Map();
  async function collect(source,target) {
    const stat=await fs.lstat(source);
    if (stat.isDirectory()) {
      for (const name of (await fs.readdir(source)).sort()) await collect(path.join(source,name),path.posix.join(target,name));
    } else if (stat.isFile()) {
      if (path.posix.isAbsolute(target) || target.includes('\\') || target.split('/').some(part=>!part || part==='..' || part==='.') || files.has(target.toLowerCase())) throw Error('Invalid or duplicate resource target');
      files.set(target.toLowerCase(),{source,target});
    } else throw Error('Resource must be a regular file or directory');
  }
  for (const [source,target] of Object.entries(resources)) await collect(path.resolve(tauriRoot,source),target);
  const directories=new Map([['',{files:[],children:new Set()}]]);
  for (const file of files.values()) {
    const parts=file.target.split('/');parts.pop();let parent='';
    for (const part of parts) {
      const relative=path.posix.join(parent,part);
      if (!directories.has(relative)) directories.set(relative,{files:[],children:new Set()});
      directories.get(parent).children.add(relative);parent=relative;
    }
    directories.get(parent).files.push(file);
  }
  const refs=[];
  function render(relative) {
    const directory=directories.get(relative),component='LicenseComponent_'+id(relative),body=[];
    refs.push(component);
    body.push(`<Component Id="${component}" Guid="${randomUUID().toUpperCase()}" Win64="yes">`);
    for (const file of directory.files) body.push(`<File Id="LicenseFile_${id(file.target)}" Source="${xml(file.source)}" Name="${xml(path.posix.basename(file.target))}" KeyPath="no" />`);
    body.push(`<RegistryValue Root="HKCU" Key="Software\\ccswitch\\CC Switch\\DistributionLicenses" Name="${id(relative)}" Type="integer" Value="1" KeyPath="yes" />`);
    if (relative) body.push(`<RemoveFolder Id="LicenseRemove_${id(relative)}" On="uninstall" />`);
    body.push('</Component>');
    for (const child of directory.children) body.push(`<Directory Id="LicenseDir_${id(child)}" Name="${xml(path.posix.basename(child))}">${render(child)}</Directory>`);
    return body.join('\n');
  }
  const body=render('');
  const output=`<?xml version="1.0" encoding="UTF-8"?>\n<Wix xmlns="http://schemas.microsoft.com/wix/2006/wi"><Fragment><DirectoryRef Id="INSTALLDIR">${body}</DirectoryRef></Fragment><Fragment><ComponentGroup Id="DistributionLicenses">${refs.map(ref=>`<ComponentRef Id="${ref}" />`).join('')}</ComponentGroup></Fragment></Wix>\n`;
  await fs.writeFile(path.join(tauriRoot,'wix/distribution-licenses.generated.wxs'),output);
  console.log(`Staged ${files.size} distribution license resources with per-user HKCU key paths`);
}

if (process.argv[1] && pathToFileURL(path.resolve(process.argv[1])).href===import.meta.url)
  await stageDistributionLicenses(process.argv[2] ?? path.resolve(path.dirname(fileURLToPath(import.meta.url)),'../src-tauri'));
