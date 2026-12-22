import fs from 'node:fs/promises';
import path from 'node:path';
import {createHash} from 'node:crypto';
import {pathToFileURL} from 'node:url';

export async function collectFrontendLicenses(source, destination) {
  const files = {};
  await fs.mkdir(path.join(destination, 'texts'), {recursive: true});
  async function visit(directory) {
    for (const item of await fs.readdir(directory, {withFileTypes: true})) {
      const file = path.join(directory, item.name);
      if (item.isDirectory() && item.name !== '.git') await visit(file);
      else if (item.isFile() && /^(license|licence|notice|copying|copyright)/i.test(item.name)
        && !/\.(js|ts|tsx|map|py|rs|so|dll|exe)$/i.test(item.name)) {
        const data = await fs.readFile(file), digest = createHash('sha256').update(data).digest('hex');
        const relative = `texts/${digest}.txt`;
        await fs.writeFile(path.join(destination, relative), data);
        files[path.relative(source, file).split(path.sep).join('/')] = {file: relative, sha256: digest};
      }
    }
  }
  await visit(source);
  if (!Object.keys(files).length) throw Error('Dependency license/NOTICE inventory is empty');
  await fs.writeFile(path.join(destination, 'inventory.json'), JSON.stringify(files, null, 2) + '\n');
  console.log(`Preserved ${Object.keys(files).length} frontend license/NOTICE files`);
  return files;
}

if (process.argv[1] && pathToFileURL(path.resolve(process.argv[1])).href === import.meta.url)
  await collectFrontendLicenses(...process.argv.slice(2));
