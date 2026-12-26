#!/usr/bin/env node
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { accessSync, chmodSync, constants, copyFileSync, cpSync, existsSync, lstatSync,
  mkdirSync, mkdtempSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { gunzipSync } from 'node:zlib';

const root = dirname(fileURLToPath(import.meta.url));
const platform = process.platform + '-' + process.arch;
const repo = 'rayrollapp/rayroll-engine';
const home = homedir();
const base = join(home, '.rayroll');
const skillName = 'rayroll-engine';
const marker = 'Installed by Rayroll Animation Engine';
const read = file => readFileSync(file, 'utf8');
const run = (file, args) => execFileSync(file, args, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] }).trim();

// Digests of the compressed assets from eugeneware/ffmpeg-static b6.1.1.
const ffmpegHashes = {
  'darwin-arm64': '8923876afa8db5585022d7860ec7e589af192f441c56793971276d450ed3bbfa',
  'darwin-x64': '929b375c1182d956c51f7ac25e0b2b0411fb01f6f407aa15c9758efeb4242106',
  'linux-arm64': '754a678672298bc68156adff58aa7385a592c2b30b1d0ae8750c45c915c4bac0',
  'linux-x64': 'bfe8a8fc511530457b528c48d77b5737527b504a3797a9bc4866aeca69c2dffa'
};

function compatible(file) {
  try {
    const codecs = run(file, ['-hide_banner', '-encoders']);
    return /\blibx264\b/.test(codecs) && /\baac\b/.test(codecs);
  } catch { return false; }
}

async function ffmpeg(temp) {
  if (process.env.RAYROLL_FFMPEG) {
    const file = resolve(process.env.RAYROLL_FFMPEG);
    if (!compatible(file)) throw Error('RAYROLL_FFMPEG must point to FFmpeg with libx264 and AAC.');
    return file;
  }
  const local = join(base, 'ffmpeg');
  if (compatible(local)) return local;
  for (const dir of process.env.PATH.split(':')) {
    if (dir.startsWith('/') && compatible(join(dir, 'ffmpeg'))) return join(dir, 'ffmpeg');
  }
  const url = 'https://github.com/eugeneware/ffmpeg-static/releases/download/b6.1.1/ffmpeg-' + platform + '.gz';
  console.log('Downloading FFmpeg from ' + url);
  const res = await fetch(url, { signal: AbortSignal.timeout(120000) });
  if (!res.ok) throw Error('FFmpeg download failed: HTTP ' + res.status);
  const data = Buffer.from(await res.arrayBuffer());
  if (createHash('sha256').update(data).digest('hex') !== ffmpegHashes[platform])
    throw Error('FFmpeg checksum mismatch. Download discarded.');
  const candidate = join(temp, 'ffmpeg');
  writeFileSync(candidate, gunzipSync(data), { mode: 0o755 });
  if (!compatible(candidate)) throw Error('Downloaded FFmpeg cannot encode libx264 and AAC.');
  renameSync(candidate, local);
  return local;
}

function binary(temp) {
  const file = 'rayroll-' + platform;
  const bundled = join(root, 'prebuilt', file);
  if (existsSync(bundled)) return bundled;
  // Private checkouts use authenticated Actions artifacts, never a public release.
  try {
    const id = run('gh', ['run', 'list', '-R', repo, '--workflow', 'binaries.yml', '--branch', 'main',
      '--status', 'success', '--limit', '1', '--json', 'databaseId', '--jq', '.[0].databaseId']);
    if (!/^\d+$/.test(id)) throw Error('No successful build.');
    run('gh', ['run', 'download', id, '-R', repo, '--name', file, '--dir', temp]);
    return join(temp, file);
  } catch (e) {
    throw Error('Cannot download private Actions build. Sign in with gh auth login or use the rayroll.tgz artifact. ' + e.message);
  }
}

function binDir() {
  const dirs = [join(home, '.local/bin'), join(home, 'bin'), dirname(process.execPath), '/usr/local/bin', '/opt/homebrew/bin'];
  for (const dir of process.env.PATH.split(':')) {
    if (!dirs.includes(dir)) continue;
    try { mkdirSync(dir, { recursive: true }); accessSync(dir, constants.W_OK); return dir; } catch {}
  }
  return dirs[0];
}

async function install(temp) {
  const launcher = join(binDir(), 'rayroll');
  const skills = [join(home, '.agents/skills'), join(process.env.CLAUDE_CONFIG_DIR || join(home, '.claude'), 'skills')];
  const targets = [...new Set(skills.map(d => join(d, skillName)))];
  for (const file of [launcher, ...targets]) {
    const stat = lstatSync(file, { throwIfNoEntry: false });
    if (!stat) continue;
    const stamp = file === launcher ? file : join(file, '.rayroll-installed');
    if (stat.isSymbolicLink() || (file === launcher && (!stat.isFile() || stat.size > 4096)) ||
        !existsSync(stamp) || !read(stamp).includes(marker))
      throw Error('Existing installation left untouched. Move it aside first: ' + file);
  }
  const exe = join(temp, 'engine');
  copyFileSync(binary(temp), exe);
  chmodSync(exe, 0o755);
  run(exe, ['check', join(root, 'hello.json')]);
  const encoder = await ffmpeg(temp);
  const installed = join(base, 'rayroll');
  renameSync(exe, installed);
  mkdirSync(dirname(launcher), { recursive: true });
  const quote = s => "'" + s.replaceAll("'", "'\\''") + "'";
  const script = ['#!/bin/sh', '# ' + marker,
    'if [ -z "$RAYROLL_FFMPEG" ]; then export RAYROLL_FFMPEG=' + quote(encoder) + '; fi',
    'exec ' + quote(installed) + ' "$@"', ''].join('\n');
  const staging = mkdtempSync(join(dirname(launcher), '.rayroll-'));
  try {
    writeFileSync(join(staging, 'rayroll'), script, { mode: 0o755 });
    renameSync(join(staging, 'rayroll'), launcher);
  } finally { rmSync(staging, { recursive: true, force: true }); }
  for (const target of targets) {
    mkdirSync(dirname(target), { recursive: true });
    const pending = mkdtempSync(join(dirname(target), '.rayroll-'));
    cpSync(join(root, '.agents/skills', skillName), pending, { recursive: true });
    copyFileSync(join(root, 'library/tutorial.json'), join(pending, 'tutorial.json'));
    writeFileSync(join(pending, '.rayroll-installed'), marker);
    const guide = join(pending, 'SKILL.md');
    writeFileSync(guide, read(guide).replace('Run `rayroll`', () => 'Run `' + quote(launcher) + '`'));
    const previous = pending + '.old';
    if (existsSync(target)) renameSync(target, previous);
    try { renameSync(pending, target); } catch (err) {
      if (existsSync(previous)) renameSync(previous, target);
      throw err;
    }
    if (existsSync(previous)) rmSync(previous, { recursive: true });
  }
  console.log('Installed ' + launcher + ' and both agent skills. Start a new chat in Codex or Claude Code.');
  if (!process.env.PATH.split(':').map(resolveDir => resolve(resolveDir)).includes(dirname(launcher)))
    console.log('To use rayroll by name, add this directory to PATH: ' + dirname(launcher));
}

try {
  if (process.argv.length !== 3 || process.argv[2] !== 'install') throw Error('Usage: rayroll install');
  if (!ffmpegHashes[platform]) throw Error('Unsupported platform: ' + platform);
  mkdirSync(base, { recursive: true });
  const temp = mkdtempSync(join(base, 'setup-'));
  try { await install(temp); } finally { rmSync(temp, { recursive: true, force: true }); }
} catch (err) {
  console.error('Rayroll setup failed:', err.cause?.message || err.message);
  process.exitCode = 1;
}
