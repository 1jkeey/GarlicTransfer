// The portable exe for Windows, in dist/GarlicTransfer-Portable-<version>-x64.exe: one file that carries
// everything (src-tauri/src/portable.rs). Works from Linux with cargo-xwin.
import { copyFileSync, readFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const pkg = JSON.parse(readFileSync(join(root, 'package.json'), 'utf8'));
const cross = process.platform !== 'win32';
const run = (program, args, cwd = root) => execFileSync(program, args, { cwd, stdio: 'inherit' });

run(process.execPath, ['scripts/build-ui.mjs']);
run(process.execPath, ['scripts/build-resources.mjs', '--windows', '--pack']);
const target = 'x86_64-pc-windows-msvc';
run('cargo', [...(cross ? ['xwin'] : []), 'build', '--release', '--target', target, '--features', 'portable,tauri/custom-protocol'], join(root, 'src-tauri'));
copyFileSync(join(root, 'src-tauri/target', target, 'release/garlic-transfer.exe'), join(root, 'dist', `GarlicTransfer-Portable-${pkg.version}-x64.exe`));
