<script lang="ts">
	import '../app.css';
	import { page } from '$app/state';
	import Toasts from '#lib/components/Toasts.svelte';
	import { motion, type MotionPref } from '#lib/motion.svelte.ts';
	import { createThemeStore, provideTheme, type ThemeMode } from '#lib/theme-context.svelte.ts';

	let { children } = $props();

	const theme = provideTheme(createThemeStore());
	motion.start();

	$effect(() => {
		document.documentElement.dataset.theme = theme.resolved;
	});

	const motionModes: { id: MotionPref; label: string }[] = [
		{ id: 'auto', label: 'Motion: system' },
		{ id: 'full', label: 'Motion: on' },
		{ id: 'reduced', label: 'Motion: off' }
	];

	const modes: { id: ThemeMode; label: string }[] = [
		{ id: 'light', label: 'Light' },
		{ id: 'auto', label: 'Auto' },
		{ id: 'dark', label: 'Dark' }
	];

	const path = $derived(page.url.pathname);
	const inPlay = $derived(path === '/play' || path.startsWith('/play/'));
</script>

<div class="app">
	<a class="skip" href="#main">Skip to content</a>
	<header class="nav">
		<a class="brand" href="/" aria-label="Pandemic home">
			<svg viewBox="0 0 24 24" width="22" height="22" aria-hidden="true">
				<circle cx="12" cy="12" r="10" fill="none" stroke="currentColor" stroke-width="2" />
				<circle cx="12" cy="12" r="3.4" fill="var(--disease-red)" />
				<circle cx="12" cy="4.6" r="2" fill="var(--disease-blue)" />
				<circle cx="18.4" cy="15.7" r="2" fill="var(--disease-yellow)" />
				<circle cx="5.6" cy="15.7" r="2" fill="var(--cube-stroke)" />
			</svg>
			<span>Pandemic</span>
			<small>fan project</small>
		</a>
		<nav aria-label="Main">
			<a href="/" aria-current={path === '/' ? 'page' : undefined}>Home</a>
			<a href="/play" aria-current={inPlay ? 'page' : undefined}>Play</a>
			<a href="/rules" aria-current={path.startsWith('/rules') ? 'page' : undefined}>Rules</a>
		</nav>
		<div class="seg" role="radiogroup" aria-label="Colour theme">
			{#each modes as m (m.id)}
				<button
					type="button"
					role="radio"
					aria-checked={theme.mode === m.id}
					class:on={theme.mode === m.id}
					onclick={() => theme.setMode(m.id)}>{m.label}</button
				>
			{/each}
		</div>
		<select
			class="motion-select"
			aria-label="Animation"
			value={motion.pref}
			onchange={(e) => motion.setPref(e.currentTarget.value as MotionPref)}
		>
			{#each motionModes as m (m.id)}
				<option value={m.id}>{m.label}</option>
			{/each}
		</select>
	</header>

	<main id="main" class:wide={inPlay}>
		{@render children()}
	</main>

	{#if !inPlay}
		<footer>
			Unofficial fan project, not affiliated with or endorsed by the publisher of the board game it
			is inspired by. All art and wording here are original.
		</footer>
	{/if}
	<Toasts />
</div>

<style>
	.app {
		min-height: 100dvh;
		display: flex;
		flex-direction: column;
	}

	.skip {
		position: absolute;
		left: -999px;
		top: 0.5rem;
		z-index: 100;
		background: var(--accent);
		color: var(--accent-ink);
		padding: 0.4rem 0.8rem;
		border-radius: 6px;
	}

	.skip:focus {
		left: 0.5rem;
	}

	.nav {
		position: sticky;
		top: 0;
		z-index: 20;
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.4rem 1.2rem;
		padding: 0.45rem 1rem;
		background: var(--bg-elev);
		border-bottom: 1px solid var(--border);
	}

	.brand {
		display: inline-flex;
		align-items: center;
		gap: 0.5rem;
		font-weight: 800;
		font-size: 1.1rem;
		color: var(--fg);
		text-decoration: none;
	}

	.brand small {
		font-weight: 500;
		font-size: 0.72rem;
		color: var(--muted);
		border: 1px solid var(--border);
		border-radius: 999px;
		padding: 0 0.45rem;
	}

	nav {
		display: flex;
		gap: 0.25rem;
		flex: 1;
	}

	nav a {
		color: var(--muted);
		text-decoration: none;
		padding: 0.35rem 0.7rem;
		border-radius: 8px;
		font-weight: 600;
	}

	nav a:hover {
		color: var(--fg);
		background: var(--panel-2);
	}

	nav a[aria-current='page'] {
		color: var(--fg);
		background: var(--panel-2);
		box-shadow: inset 0 -2px 0 var(--accent);
	}

	.seg {
		display: inline-flex;
		border: 1px solid var(--border);
		border-radius: 8px;
		overflow: hidden;
	}

	.motion-select {
		min-height: 2rem;
		padding: 0.2rem 0.5rem;
		font-size: 0.85rem;
	}

	.seg button {
		background: transparent;
		border: 0;
		padding: 0.3rem 0.7rem;
		cursor: pointer;
		color: var(--muted);
		font-size: 0.85rem;
		min-height: 2rem;
	}

	.seg button.on {
		background: var(--accent);
		color: var(--accent-ink);
		font-weight: 700;
	}

	main {
		flex: 1;
		width: 100%;
		max-width: 62rem;
		margin: 0 auto;
		padding: 1.2rem 1rem 2rem;
	}

	main.wide {
		max-width: none;
		padding: 0.6rem 0.6rem 1rem;
	}

	footer {
		text-align: center;
		color: var(--muted);
		font-size: 0.82rem;
		padding: 1rem;
		border-top: 1px solid var(--border);
	}
</style>
