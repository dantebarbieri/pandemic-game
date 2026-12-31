#!/usr/bin/env node
// Rebuilds the vendored shared-accounts browser packages in `frontend/vendor/`.
//
// The packages are not published to npm, so we build them from a pinned commit of
// dantebarbieri/game-accounts and commit the `pnpm pack` tarballs. CI and Docker then install
// them from disk with `--frozen-lockfile`, without network access to GitHub or a build step.
// The commit is the `game-accounts` rev in the root Cargo.toml, so server and browser move together.
// Run this only to move to a new pin: `node scripts/vendor-accounts.mjs`, then `pnpm install` and
// commit `vendor/`, `pnpm-workspace.yaml` and `pnpm-lock.yaml`.
import { execFileSync } from 'node:child_process';
import { mkdtempSync, mkdirSync, readdirSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const frontend = join(dirname(fileURLToPath(import.meta.url)), '..');
const cargo = readFileSync(join(frontend, '../Cargo.toml'), 'utf8');
const rev = /^game-accounts = .*rev = "([0-9a-f]{40})"/m.exec(cargo)?.[1];
if (!rev) throw new Error('Cargo.toml does not pin game-accounts to a full commit SHA');
const vendor = join(frontend, 'vendor');
const work = mkdtempSync(join(tmpdir(), 'game-accounts-'));
const shell = process.platform === 'win32';
const run = (cmd, args, cwd) => execFileSync(cmd, args, { cwd, stdio: 'inherit', shell });

try {
	run('git', ['init', '-q'], work);
	run('git', ['fetch', '-q', '--depth', '1', 'https://github.com/dantebarbieri/game-accounts', rev], work);
	run('git', ['checkout', '-q', 'FETCH_HEAD'], work);
	run('pnpm', ['install', '--frozen-lockfile'], work);
	run('pnpm', ['--filter', '@danteb/accounts-client', 'build'], work);

	rmSync(vendor, { recursive: true, force: true });
	mkdirSync(vendor);
	for (const pkg of ['client']) {
		const dir = join(work, 'packages', pkg);
		run('pnpm', ['pack', '--pack-destination', vendor], dir);
	}
	console.log(`vendored game-accounts@${rev}:`, readdirSync(vendor).join(', '));
} finally {
	rmSync(work, { recursive: true, force: true });
}
