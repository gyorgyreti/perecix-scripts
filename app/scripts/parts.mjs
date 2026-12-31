// What the installer carries beside the app: the program the AIs start, and uv, which sets up the Python of the scripts.
// uv is one exact version, checked by its hash; UV_ZIP names an already downloaded one.
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { copyFileSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const UV = '0.14.0', HASH = '4599e5fcab7f4eb1c1524c2ead0a95f825971b5d32015cdc22477193b4b7e27f';
const here = fileURLToPath(new URL('.', import.meta.url)), out = join(here, '../src-tauri/parts');
const run = (exe, args, more = {}) => execFileSync(exe, args, { cwd: join(here, '../..'), stdio: ['ignore', 'pipe', 'inherit'], ...more });

mkdirSync(out, { recursive: true });
run('cargo', ['build', '--release', '-p', 'scripts-mcp']);
const target = JSON.parse(run('cargo', ['metadata', '--no-deps', '--format-version', '1'], { maxBuffer: 1e8 })).target_directory;
copyFileSync(join(target, 'release/perecix-scripts-mcp.exe'), join(out, 'perecix-scripts-mcp.exe'));

const mark = join(out, 'uv.version');
if (!existsSync(join(out, 'uv.exe')) || !existsSync(mark) || readFileSync(mark, 'utf8') !== HASH) {
  let zip = process.env.UV_ZIP;
  if (!zip) {
    const r = await fetch(`https://github.com/astral-sh/uv/releases/download/${UV}/uv-x86_64-pc-windows-msvc.zip`);
    if (!r.ok) throw new Error(`uv: HTTP ${r.status}`);
    writeFileSync((zip = join(tmpdir(), `uv-${UV}-${process.pid}.zip`)), Buffer.from(await r.arrayBuffer()));
  }
  const hash = createHash('sha256').update(readFileSync(zip)).digest('hex');
  if (hash !== HASH) throw new Error(`uv: the hash is ${hash}`);
  // Windows' own tar opens zip files as well.
  run(join(process.env.SystemRoot, 'System32/tar.exe'), ['-xf', zip, '-C', out, 'uv.exe']);
  if (!process.env.UV_ZIP) rmSync(zip);
  writeFileSync(mark, HASH);
}
copyFileSync(join(here, 'uv-LICENSE-MIT.txt'), join(out, 'uv-LICENSE.txt'));
