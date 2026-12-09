<script lang="ts">
	import '../app.css';
	import { page } from '$app/state';
	import Toasts from '#lib/components/Toasts.svelte';
	import Icon from '#lib/components/ui/Icon.svelte';
	import Logo from '#lib/components/ui/Logo.svelte';
	import type { IconName } from '#lib/art/icons.ts';
	import { motion, type MotionPref } from '#lib/motion.svelte.ts';
	import { createThemeStore, provideTheme, type ThemeMode } from '#lib/theme-context.svelte.ts';

	let { children } = $props();

	const theme = provideTheme(createThemeStore());
	motion.start();

	$effect(() => {
		document.documentElement.dataset.theme = theme.resolved;
		document
			.querySelector('meta[name="theme-color"]')
			?.setAttribute('content', theme.resolved === 'light' ? '#ebe3cb' : '#0f1823');
	});

	const motionModes: { id: MotionPref; label: string }[] = [
		{ id: 'auto', label: 'Motion: system' },
		{ id: 'full', label: 'Motion: on' },
		{ id: 'reduced', label: 'Motion: off' }
	];

	const modes: { id: ThemeMode; label: string; icon: IconName }[] = [
		{ id: 'light', label: 'Light', icon: 'sun' },
		{ id: 'auto', label: 'Auto', icon: 'auto' },
		{ id: 'dark', label: 'Dark', icon: 'moon' }
	];

	const path = $derived(page.url.pathname);
	const inPlay = $derived(path === '/play' || path.startsWith('/play/'));
</script>

<div class="app">
	<a class="skip" href="#main">Skip to content</a>
	<header class="nav">
		<a class="brand" href="/" aria-label="Pandemic home">
			<Logo size={30} />
			<span class="word">Pandemic</span>
			<small>fan project</small>
		</a>
		<nav aria-label="Main">
			<a href="/" aria-current={path === '/' ? 'page' : undefined}>Home</a>
			<a href="/play" aria-current={inPlay ? 'page' : undefined}>Play</a>
			<a href="/rules" aria-current={path.startsWith('/rules') ? 'page' : undefined}>Rules</a>
		</nav>
		<div class="seg theme" role="radiogroup" aria-label="Colour theme">
			{#each modes as m (m.id)}
				<button
					type="button"
					role="radio"
					aria-checked={theme.mode === m.id}
					class:on={theme.mode === m.id}
					onclick={() => theme.setMode(m.id)}
				>
					<Icon name={m.icon} size={15} />
					<span class="lbl">{m.label}</span>
				</button>
			{/each}
		</div>
		<span class="motion">
			<Icon name="gear" size={15} />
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
		</span>
	</header>

	<main id="main" class:wide={inPlay}>
		{@render children()}
	</main>

	{#if !inPlay}
		<footer>
			<Logo size={22} />
			<p>
				Unofficial fan project, not affiliated with or endorsed by the publisher of the board game it
				is inspired by. All art and wording here are original.
			</p>
			<p class="fine"><a href="/rules#credits">Fonts and credits</a></p>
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
		font-weight: 700;
		padding: 0.45rem 0.9rem;
		border-radius: var(--radius-sm);
		box-shadow: var(--shadow-md);
	}

	.skip:focus {
		left: 0.5rem;
	}

	.nav {
		position: sticky;
		top: 0;
		z-index: 20;
		display: grid;
		grid-template-columns: auto 1fr auto;
		grid-template-areas:
			'brand . theme'
			'nav . motion';
		align-items: center;
		gap: 0.3rem 0.8rem;
		padding: 0.5rem 0.9rem;
		background: color-mix(in srgb, var(--bg-elev) 86%, transparent);
		-webkit-backdrop-filter: blur(14px) saturate(1.3);
		backdrop-filter: blur(14px) saturate(1.3);
		border-bottom: 1px solid var(--border);
		box-shadow:
			inset 0 -1px 0 var(--hairline),
			0 6px 18px -12px rgba(0, 0, 0, 0.6);
	}

	.nav::after {
		content: '';
		position: absolute;
		left: 0;
		right: 0;
		bottom: -1px;
		height: 1px;
		background: linear-gradient(90deg, transparent, color-mix(in srgb, var(--accent) 55%, transparent), transparent);
		opacity: 0.55;
		pointer-events: none;
	}

	.brand {
		grid-area: brand;
		display: inline-flex;
		align-items: center;
		gap: 0.55rem;
		color: var(--fg-strong);
		text-decoration: none;
		border-radius: var(--radius-sm);
	}

	.word {
		font-family: var(--font-display);
		font-weight: 700;
		font-size: 1.35rem;
		letter-spacing: 0.01em;
		line-height: 1;
	}

	.brand small {
		font-weight: 700;
		font-size: 0.62rem;
		letter-spacing: 0.12em;
		text-transform: uppercase;
		white-space: nowrap;
		color: var(--muted);
		border: 1px solid var(--border-strong);
		border-radius: 999px;
		padding: 0.1rem 0.5rem;
	}

	@media (max-width: 559px) {
		.brand small {
			display: none;
		}

		.motion > :global(svg) {
			display: none;
		}

		.motion-select {
			padding-left: 0.8rem !important;
			padding-right: 1.7rem !important;
			font-size: 0.8rem !important;
		}

		.nav {
			column-gap: 0.5rem;
			padding-inline: 0.7rem;
		}

		.word {
			font-size: 1.2rem;
		}
	}

	nav {
		grid-area: nav;
		display: flex;
		gap: 0.15rem;
	}

	nav a {
		position: relative;
		color: var(--muted);
		text-decoration: none;
		padding: 0.4rem 0.75rem;
		border-radius: 999px;
		font-weight: 650;
		font-size: 0.95rem;
		transition:
			color 0.15s var(--ease),
			background 0.15s var(--ease);
	}

	nav a:hover {
		color: var(--fg-strong);
		background: color-mix(in srgb, var(--fg) 8%, transparent);
	}

	nav a[aria-current='page'] {
		color: var(--fg-strong);
		background: color-mix(in srgb, var(--accent) 14%, transparent);
	}

	nav a[aria-current='page']::after {
		content: '';
		position: absolute;
		left: 50%;
		bottom: 2px;
		width: 1.1rem;
		height: 2px;
		translate: -50% 0;
		border-radius: 2px;
		background: var(--accent);
	}

	.theme {
		grid-area: theme;
		justify-self: end;
	}

	.theme button {
		display: inline-flex;
		align-items: center;
		gap: 0.35rem;
	}

	.lbl {
		position: absolute;
		width: 1px;
		height: 1px;
		margin: -1px;
		overflow: hidden;
		clip-path: inset(50%);
		white-space: nowrap;
	}

	.motion {
		grid-area: motion;
		justify-self: end;
		position: relative;
		display: inline-flex;
		align-items: center;
		color: var(--muted);
	}

	.motion > :global(svg) {
		position: absolute;
		left: 0.65rem;
		pointer-events: none;
	}

	.motion-select {
		min-height: 2rem;
		padding: 0.2rem 2rem 0.2rem 2rem;
		font-size: 0.85rem;
		font-weight: 600;
		border-radius: 999px;
		color: var(--fg);
	}

	main {
		flex: 1;
		width: 100%;
		max-width: 66rem;
		margin: 0 auto;
		padding: 1.4rem 1rem 2.4rem;
	}

	main.wide {
		max-width: none;
		padding: 0.6rem 0.6rem 1rem;
	}

	footer {
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: 0.5rem;
		text-align: center;
		color: var(--muted);
		font-size: 0.82rem;
		padding: 1.4rem 1rem 1.8rem;
		border-top: 1px solid var(--border);
		background: linear-gradient(180deg, transparent, color-mix(in srgb, var(--bg-deep) 70%, transparent));
	}

	footer p {
		margin: 0;
		max-width: 44rem;
		line-height: 1.5;
	}

	footer .fine a {
		color: var(--muted);
		text-decoration-color: var(--border-strong);
		text-underline-offset: 3px;
	}

	footer .fine a:hover {
		color: var(--fg-strong);
	}

	@media (min-width: 760px) {
		.nav {
			grid-template-columns: auto auto 1fr auto auto;
			grid-template-areas: 'brand nav . theme motion';
			gap: 0.4rem 1.2rem;
			padding: 0.55rem 1.2rem;
		}

		.lbl {
			position: static;
			width: auto;
			height: auto;
			margin: 0;
			overflow: visible;
			clip-path: none;
		}
	}
</style>
