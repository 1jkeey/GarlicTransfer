'use strict';

// An external save is often more than one
// file. A PS4 save is "<name>" with its sealed key "<name>.bin" next to it, and
// some PS5 saves come with a .bin too. "Add save file" takes several files,
// and the files that belong with the chosen one (same folder) are added
// without asking. Two files or more are copied to one folder, which the
// backend already uploads as one save.

const fs = require('fs');
const path = require('path');

const TITLE = /(?:PPSA|CUSA)\d{5}/;

// Function = Companions
// Names that belong with this save file: its key for a save, its save for a
// key ("<name>" or "sdimg_<name>").
function companions(name) {
  const lower = name.toLowerCase();
  if (lower.endsWith('.bin')) {
    const base = name.slice(0, -4);
    return [base, `sdimg_${base}`];
  }
  const names = [`${name}.bin`];
  if (lower.startsWith('sdimg_')) names.push(`${name.slice(6)}.bin`);
  return names;
}

// Function = Paired Files
// The chosen files plus their companions found in the same folder, without
// duplicates (case ignored, like the PS5).
function pairedFiles(selected, { readdir = fs.readdirSync, stat = fs.statSync } = {}) {
  const files = [];
  const names = new Set();
  const add = file => {
    const key = path.basename(file).toLowerCase();
    if (names.has(key)) return;
    names.add(key);
    files.push(file);
  };
  for (const file of selected) {
    if (typeof file !== 'string' || !path.isAbsolute(file)) continue;
    add(file);
    let siblings = [];
    try { siblings = readdir(path.dirname(file)); } catch { continue; }
    for (const wanted of companions(path.basename(file))) {
      const match = siblings.find(item => item.toLowerCase() === wanted.toLowerCase());
      if (!match) continue;
      const full = path.join(path.dirname(file), match);
      try { if (stat(full).isFile()) add(full); } catch {}
    }
  }
  return files;
}

// Function = Label
// The name shown on the Upload page: the save, not its key.
function saveLabel(files) {
  const save = files.find(file => !/\.bin$/i.test(file)) || files[0];
  return path.basename(save);
}

// Function = Stage
// One file is used where it is. Several are copied into
// <workspace>/<save name>/, a folder the backend takes as one save. The game
// ID found in the original path is kept in the folder path, so the Upload page
// still fills it in.
function stageExternalFiles(files, workspace, { copy = fs.copyFileSync, mkdir = fs.mkdirSync } = {}) {
  if (!Array.isArray(files) || !files.length) return null;
  if (files.length === 1) return files[0];
  const title = files.map(file => file.toUpperCase().match(TITLE)?.[0]).find(Boolean);
  const folder = path.join(title ? `${workspace}-${title}` : workspace, saveLabel(files));
  mkdir(folder, { recursive: true });
  for (const file of files) copy(file, path.join(folder, path.basename(file)));
  return folder;
}

module.exports = { companions, pairedFiles, saveLabel, stageExternalFiles };
