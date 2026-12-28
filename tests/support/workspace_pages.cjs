// Reads and writes parts of a file, like the backend of the file editor
// (src-tauri/core/src/workspace.rs), for the tests of the page.
const fs = require('node:fs/promises');
const path = require('node:path');

async function readWorkspacePage({ root, path: name, offset, length }) {
  const file = await fs.open(path.join(root, name));
  try {
    const { size } = await file.stat();
    const { buffer, bytesRead } = await file.read(Buffer.alloc(length), 0, length, offset);
    return { data: buffer.subarray(0, bytesRead).toString('base64'), size, version: '1' };
  } finally { await file.close(); }
}

async function writeWorkspacePages({ root, path: name, edits }) {
  const target = path.join(root, name), result = `${target}.new`;
  const source = await fs.open(target), output = await fs.open(result, 'w');
  try {
    const { size } = await source.stat();
    let at = 0;
    const copy = async end => {
      for (const buffer = Buffer.alloc(1 << 20); at < end;) {
        const { bytesRead } = await source.read(buffer, 0, Math.min(buffer.length, end - at), at);
        await output.write(buffer.subarray(0, bytesRead));
        at += bytesRead;
      }
    };
    for (const edit of edits) {
      await copy(edit.offset);
      await output.write(Buffer.from(edit.data, 'base64'));
      at = edit.offset + edit.length;
    }
    await copy(size);
  } finally { await source.close(); await output.close(); }
  await fs.rename(result, target);
  return { root, files: [{ path: name, size: (await fs.stat(target)).size }] };
}

module.exports = { readWorkspacePage, writeWorkspacePages };
