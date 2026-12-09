// Builds the wasm-pack bundle into src/lib/pkg when it is missing or older than
// the Rust sources it is built from. Inside the Docker image only `frontend/` is
// present (the bundle is copied in from an earlier stage), so a missing source
// tree just means "nothing to rebuild".
import { existsSync, readdirSync, statSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const repo = resolve(root, '..');
const bundle = join(root, 'src', 'lib', 'pkg', 'pandemic_wasm_bg.wasm');
const sources = [
	join(repo, 'pandemic-core', 'src'),
	join(repo, 'pandemic-core', 'Cargo.toml'),
	join(repo, 'pandemic-wasm', 'src'),
	join(repo, 'pandemic-wasm', 'Cargo.toml'),
	join(repo, 'Cargo.toml')
];

function newest(path) {
	if (!existsSync(path)) return 0;
	const stat = statSync(path);
	if (!stat.isDirectory()) return stat.mtimeMs;
	let latest = stat.mtimeMs;
	for (const entry of readdirSync(path)) latest = Math.max(latest, newest(join(path, entry)));
	return latest;
}

const haveSources = existsSync(join(repo, 'pandemic-wasm', 'Cargo.toml'));
const haveBundle = existsSync(bundle);
const stale = haveBundle && haveSources && Math.max(...sources.map(newest)) > statSync(bundle).mtimeMs;

if (haveBundle && !stale) process.exit(0);
if (!haveSources) {
	console.error('src/lib/pkg is missing and ../pandemic-wasm is not available to build it.');
	process.exit(1);
}

console.log(haveBundle ? 'WASM bundle is stale, rebuilding...' : 'WASM bundle missing, building...');
const result = spawnSync(
	'wasm-pack',
	['build', '../pandemic-wasm', '--target', 'web', '--release', '--out-dir', '../frontend/src/lib/pkg'],
	{ cwd: root, stdio: 'inherit', shell: true }
);
process.exit(result.status ?? 1);
