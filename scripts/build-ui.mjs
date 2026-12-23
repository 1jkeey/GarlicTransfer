// Builds the interface: src/*.ts → dist/ui/*.js, with the page and its styles. `--dev` keeps the code readable (tests, npm start).
import { cpSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';
import { build, transform } from 'esbuild';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const source = join(root, 'src');
const target = join(root, 'dist', 'ui');
const minify = !process.argv.includes('--dev');

rmSync(target, { recursive: true, force: true });
const files = readdirSync(source, { recursive: true, withFileTypes: true }).filter(entry => entry.isFile()).map(entry => relative(source, join(entry.parentPath, entry.name)));
await Promise.all(files.map(async file => {
  const output = join(target, file.replace(/\.ts$/, '.js'));
  mkdirSync(dirname(output), { recursive: true });
  if (file.endsWith('.d.ts') || file.endsWith('.md')) return;
  if (file === 'bridge.ts') {
    await build({ entryPoints: [join(source, file)], outfile: output, bundle: true, format: 'iife', target: 'es2022', minify, logLevel: 'warning' });
  } else if (/\.(ts|css)$/.test(file)) {
    // Scripts share their names with each other: they are never renamed.
    const { code } = await transform(readFileSync(join(source, file), 'utf8'), {
      loader: file.endsWith('.ts') ? 'ts' : 'css', target: 'es2022', charset: 'utf8', sourcefile: file, minifyWhitespace: minify, minifySyntax: false,
      tsconfigRaw: { compilerOptions: { alwaysStrict: false } },
    });
    writeFileSync(output, code);
  } else {
    cpSync(join(source, file), output);
  }
}));
// Shown when the mascot of a skin cannot be read.
mkdirSync(join(target, 'skins/cmp'), { recursive: true });
cpSync(join(root, 'data/skins/cmp/mascot.png'), join(target, 'skins/cmp/mascot.png'));
console.log(`Interface built in dist/ui (${files.length} files${minify ? '' : ', readable'}).`);
