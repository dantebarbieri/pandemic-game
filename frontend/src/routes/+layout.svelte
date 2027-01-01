<script lang="ts">
	import '../app.css';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { onMount } from 'svelte';
	import { dev } from '$app/env';
	import OfflineBanner from '#lib/components/OfflineBanner.svelte';
	import Toasts from '#lib/components/Toasts.svelte';
	import UpdatePrompt from '#lib/components/UpdatePrompt.svelte';
	import Icon from '#lib/components/ui/Icon.svelte';
	import Logo from '#lib/components/ui/Logo.svelte';
	import type { IconName } from '#lib/art/icons.ts';
	import AccountHeader from '#lib/components/AccountHeader.svelte';
	import { motion, type MotionPref } from '#lib/motion.svelte.ts';
	import { ALL_GAMES_URL } from '#lib/paths.ts';
	import { connectivity } from '#lib/play/connectivity.svelte.ts';
	import { installPrompt } from '#lib/pwa/install.svelte.ts';
	import { pwaUpdate, shouldRegister } from '#lib/pwa/update.svelte.ts';
	import { createThemeStore, provideTheme, type ThemeMode } from '#lib/theme-context.svelte.ts';

	let { children } = $props();

	const theme = provideTheme(createThemeStore());
	motion.start();

	// The worker is skipped in dev (hot reload and a cache do not mix) unless asked for with
	// localStorage['pandemic:sw'] = 'dev'.
	onMount(() => {
		const stopConnectivity = connectivity.start();
		installPrompt.start();
		let devOptIn = false;
		try {
			devOptIn = localStorage.getItem('pandemic:sw') === 'dev';
		} catch {
			/* storage blocked */
		}
		if (
			shouldRegister({
				dev,
				secure: window.isSecureContext,
				hasWorker: 'serviceWorker' in navigator,
				devOptIn
			})
		) {
			void pwaUpdate.start();
			const recheck = () => {
				if (document.visibilityState === 'visible') void pwaUpdate.check();
			};
			document.addEventListener('visibilitychange', recheck);
			const timer = setInterval(recheck, 60 * 60 * 1000);
			return () => {
				stopConnectivity();
				document.removeEventListener('visibilitychange', recheck);
				clearInterval(timer);
			};
		}
		return stopConnectivity;
	});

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

	const route = $derived(page.route.id ?? '');
	const inPlay = $derived(route.startsWith('/play'));
	const shared = $derived(route.startsWith('/shared'));
	// A replay shows the same board as a live game, so it gets the same full-width layout.
	const wide = $derived(inPlay || route.startsWith('/replay') || shared);
</script>

<div class="app">
	<a class="skip" href="#main">Skip to content</a>
	<header class="nav">
		<a class="brand" href={resolve('/')} aria-label="Pandemic home">
			<Logo size={30} />
			<span class="word">Pandemic</span>
			<small>fan project</small>
		</a>
		<nav aria-label="Main">
			<a href={resolve('/')} aria-current={route === '/' ? 'page' : undefined}>Home</a>
			<a href={resolve('play')} aria-current={inPlay ? 'page' : undefined}>Play</a>
			<a href={resolve('/rules')} aria-current={route.startsWith('/rules') ? 'page' : undefined}>Rules</a>
			<a href={resolve('/replay')} aria-current={route.startsWith('/replay') || route.startsWith('/simulate') ? 'page' : undefined}>Replays</a>
			<a href={ALL_GAMES_URL}>All games</a>
		</nav>
		<div class="seg theme" role="radiogroup" aria-label="Color theme">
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
		<!-- A shared replay is for anyone, so that page neither asks for an account nor looks one up. -->
		<div class="acct">{#if !shared}<AccountHeader />{/if}</div>
	</header>
	<OfflineBanner />

	<main id="main" class:wide>
		{@render children()}
	</main>

	{#if !wide}
		<footer>
			<Logo size={22} />
			<p>
				Unofficial fan project, not affiliated with or endorsed by the publisher of the board game it
				is inspired by. All art and wording here are original.
			</p>
			<p class="fine"><a href={resolve('/rules#credits')}>Fonts and credits</a></p>
		</footer>
	{/if}
	<div class="notices">
		<UpdatePrompt />
		<Toasts />
	</div>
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

	/* The update prompt (left) and toasts (right) share one bottom stack. Side by side when both
	   fit; otherwise wrap-reverse puts the toasts on a row above, so they never cover Reload/Later. */
	.notices {
		position: fixed;
		left: max(0.8rem, env(safe-area-inset-left));
		right: max(0.8rem, env(safe-area-inset-right));
		bottom: max(0.8rem, env(safe-area-inset-bottom));
		z-index: 200;
		display: flex;
		flex-wrap: wrap-reverse;
		justify-content: space-between;
		/* With wrap-reverse the cross-start edge is the bottom. */
		align-items: flex-start;
		/* No row gap: the update prompt adds its own top margin, so an empty prompt region never
		   lifts the toasts off the bottom edge. */
		gap: 0 0.5rem;
		pointer-events: none;
	}

	.nav {
		position: sticky;
		top: 0;
		z-index: 20;
		display: grid;
		grid-template-columns: auto 1fr auto;
		grid-template-areas:
			'brand . theme'
			'nav . motion'
			'acct acct acct';
		align-items: center;
		gap: 0.3rem 0.8rem;
		padding: calc(0.5rem + env(safe-area-inset-top, 0px)) calc(0.9rem + env(safe-area-inset-right, 0px))
			0.5rem calc(0.9rem + env(safe-area-inset-left, 0px));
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

	@media (pointer: coarse) {
		.brand {
			min-height: 2.75rem;
		}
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
			grid-template-columns: minmax(0, 1fr) auto;
			grid-template-areas:
				'brand theme'
				'nav motion'
				'acct acct';
			column-gap: 0.5rem;
			padding-inline: calc(0.7rem + env(safe-area-inset-left, 0px)) calc(0.7rem + env(safe-area-inset-right, 0px));
		}

		/* Five links and the motion menu don't fit one row on a small phone. Wrapping made the
		   sticky header three rows tall, so the links scroll sideways instead. */
		nav {
			min-width: 0;
			gap: 0;
			/* Room for the focus ring, which the scroller would otherwise clip. */
			padding-block: 3px;
			overflow-x: auto;
			scrollbar-width: none;
			mask-image: linear-gradient(to right, #000 calc(100% - 1.5rem), transparent);
		}

		nav a {
			flex: none;
			white-space: nowrap;
			padding-inline: 0.6rem !important;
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

	.acct {
		grid-area: acct;
		min-width: 0;
	}

	.acct:empty {
		display: none;
	}

	main {
		flex: 1;
		width: 100%;
		max-width: 66rem;
		margin: 0 auto;
		padding: 1.4rem calc(1rem + env(safe-area-inset-right, 0px)) 2.4rem calc(1rem + env(safe-area-inset-left, 0px));
	}

	main.wide {
		max-width: none;
		padding: 0.6rem calc(0.6rem + env(safe-area-inset-right, 0px)) calc(1rem + env(safe-area-inset-bottom, 0px))
			calc(0.6rem + env(safe-area-inset-left, 0px));
	}

	footer {
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: 0.5rem;
		text-align: center;
		color: var(--muted);
		font-size: 0.82rem;
		padding: 1.4rem 1rem calc(1.8rem + env(safe-area-inset-bottom, 0px));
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

	@media (max-width: 759px), (max-height: 520px) {
		/* A sticky two-row header would cost a fifth of a phone screen (or more in landscape). */
		.nav {
			position: static;
		}
	}

	@media (pointer: coarse) {
		nav a {
			display: inline-flex;
			align-items: center;
			min-height: 2.75rem;
			padding-inline: 0.85rem;
		}

		.motion-select {
			min-height: 2.75rem;
		}

		footer .fine a {
			display: inline-block;
			padding-block: 0.7rem;
		}
	}

	@media (min-width: 1120px) {
		.nav {
			grid-template-columns: auto auto minmax(0, 1fr) auto auto;
			grid-template-areas:
				'brand nav . theme motion'
				'acct acct acct acct acct';
			gap: 0.4rem 1.2rem;
			padding: calc(0.55rem + env(safe-area-inset-top, 0px)) calc(1.2rem + env(safe-area-inset-right, 0px))
				0.55rem calc(1.2rem + env(safe-area-inset-left, 0px));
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
