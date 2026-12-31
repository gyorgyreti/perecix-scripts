// What the installer carries beside the app: the program the AIs start, and uv, which sets up the Python of the scripts.
// uv is one exact version, checked by its hash; UV_FILES names a folder where it has already been downloaded to.
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const UV = '0.14.0', windows = process.platform === 'win32';
// The file, its hash, and the kind of processor as Rust calls it. The Mac's installer is for both kinds.
const FILES = windows
  ? [['uv-x86_64-pc-windows-msvc.zip', '4599e5fcab7f4eb1c1524c2ead0a95f825971b5d32015cdc22477193b4b7e27f', '']]
  : [
      ['uv-aarch64-apple-darwin.tar.gz', '9f29a3f22aff771cb5695eb5e3f77e359177e6d09ea0278b0aa3928ec6b63fb1', 'aarch64-apple-darwin'],
      ['uv-x86_64-apple-darwin.tar.gz', '07fdb9ee2c47f75a690aa112499a47795d16f4d4c6003e1fb039d129a7f75f45', 'x86_64-apple-darwin'],
    ];
const here = fileURLToPath(new URL('.', import.meta.url)), out = join(here, '../src-tauri/parts');
const run = (exe, args, more = {}) => execFileSync(exe, args, { cwd: join(here, '../..'), stdio: ['ignore', 'pipe', 'inherit'], ...more });
// Tauri looks for the programs beside the app under this name.
const both = (name) => join(out, `${name}-universal-apple-darwin`);

mkdirSync(out, { recursive: true });
const target = JSON.parse(run('cargo', ['metadata', '--no-deps', '--format-version', '1'], { maxBuffer: 1e8 })).target_directory;
if (windows) {
  run('cargo', ['build', '--release', '-p', 'scripts-mcp']);
  copyFileSync(join(target, 'release/perecix-scripts-mcp.exe'), join(out, 'perecix-scripts-mcp.exe'));
} else {
  run('cargo', ['build', '--release', '-p', 'scripts-mcp', ...FILES.flatMap((f) => ['--target', f[2]])]);
  run('lipo', ['-create', '-output', both('perecix-scripts-mcp'), ...FILES.map((f) => join(target, f[2], 'release/perecix-scripts-mcp'))]);
}

const mark = join(out, 'uv.version'), wanted = FILES.map((f) => f[1]).join(' '), uv = windows ? join(out, 'uv.exe') : both('uv');
if (!existsSync(uv) || !existsSync(mark) || readFileSync(mark, 'utf8') !== wanted) {
  const tmp = mkdtempSync(join(tmpdir(), 'uv-'));
  const programs = [];
  for (const [file, hash, kind] of FILES) {
    let packed = process.env.UV_FILES && join(process.env.UV_FILES, file);
    if (!packed) {
      const r = await fetch(`https://github.com/astral-sh/uv/releases/download/${UV}/${file}`);
      if (!r.ok) throw new Error(`uv: HTTP ${r.status}`);
      writeFileSync((packed = join(tmp, file)), Buffer.from(await r.arrayBuffer()));
    }
    const got = createHash('sha256').update(readFileSync(packed)).digest('hex');
    if (got !== hash) throw new Error(`${file}: the hash is ${got}`);
    // Windows' own tar opens zip files as well.
    if (windows) run(join(process.env.SystemRoot, 'System32/tar.exe'), ['-xf', packed, '-C', out, 'uv.exe']);
    else {
      run('/usr/bin/tar', ['-xzf', packed, '-C', tmp, `uv-${kind}/uv`]);
      programs.push(join(tmp, `uv-${kind}/uv`));
    }
  }
  if (!windows) run('lipo', ['-create', '-output', uv, ...programs]);
  rmSync(tmp, { recursive: true });
  writeFileSync(mark, wanted);
}
copyFileSync(join(here, 'uv-LICENSE-MIT.txt'), join(out, 'uv-LICENSE.txt'));
