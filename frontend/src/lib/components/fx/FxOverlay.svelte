<script lang="ts">
	import { colorKey } from '#lib/fx/geometry.ts';
	import { fx } from '#lib/fx/player.svelte.ts';
	import type { BannerCue, BannerTone, CueKind } from '#lib/fx/types.ts';
	import { motion } from '#lib/motion.svelte.ts';

	interface Props {
		/** Outbreak count to show: the value before the effects that are still to play. */
		outbreaks: number;
	}

	let { outbreaks }: Props = $props();

	const HEAVY: ReadonlySet<CueKind> = new Set(['card', 'ripple', 'travel', 'banner', 'burst', 'shimmer', 'wash']);

	const all = $derived([...fx.active, ...fx.pending]);
	const banners = $derived(fx.active.filter((c): c is BannerCue => c.kind === 'banner'));
	const washes = $derived(fx.active.filter((c) => c.kind === 'wash'));
	const showHud = $derived(all.some((c) => c.kind === 'ripple' || c.kind === 'counter'));
	const bump = $derived(fx.active.some((c) => c.kind === 'counter'));
	const heavy = $derived(!motion.reduced && all.some((c) => HEAVY.has(c.kind)));

	// The skip button waits a moment so quick moves never flash it.
	let showSkip = $state(false);
	$effect(() => {
		if (!heavy) {
			showSkip = false;
			return;
		}
		const timer = setTimeout(() => (showSkip = true), 650);
		return () => clearTimeout(timer);
	});

	const cured = $derived(banners.find((b) => b.tone === 'cure')?.detail ?? '');
	const announce = $derived(
		[showHud ? `Outbreak counter ${outbreaks} of 8.` : '', cured ? `${cured}.` : ''].filter(Boolean).join(' ')
	);

	const ICONS: Record<BannerTone, string> = {
		epidemic: 'M12 3 22 20H2ZM12 9v5M12 16.6v.4',
		intensify: 'M4 8h12l-3-3M20 16H8l3 3',
		cure: 'M9 3h6M10 3v6L5 19.2a1.4 1.4 0 0 0 1.3 1.8h11.4a1.4 1.4 0 0 0 1.3-1.8L14 9V3M8 15h8',
		eradicated: 'M12 2l2.2 7.8L22 12l-7.8 2.2L12 22l-2.2-7.8L2 12l7.8-2.2Z',
		event: 'M7 3h10a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2ZM12 8v6M9 11h6',
		win: 'M12 3l2.6 5.6 6.1.7-4.5 4.2 1.2 6L12 16.5 6.6 19.5l1.2-6L3.3 9.3l6.1-.7Z',
		loss: 'M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18ZM8.5 8.5l7 7M15.5 8.5l-7 7'
	};

	const TONE_VAR: Record<BannerTone, string> = {
		epidemic: '#e0463d',
		intensify: '#b58cff',
		cure: 'var(--accent)',
		eradicated: 'var(--accent)',
		event: 'var(--accent)',
		win: '#f4c95d',
		loss: '#8fa6c4'
	};

	const toneStyle = (b: BannerCue) =>
		`--dur: ${b.dur}ms; --tone: ${b.color ? `var(--fx-${colorKey(b.color)})` : TONE_VAR[b.tone]}`;

	const SPARKS = Array.from({ length: 26 }, (_, i) => ({
		x: (i * 37 + 11) % 100,
		d: 1400 + ((i * 211) % 1100),
		w: (i * 97) % 900,
		s: 5 + (i % 4) * 2,
		h: i % 3
	}));

	function skip() {
		fx.skip();
	}
</script>

<svelte:window onkeydown={(e) => e.key === 'Escape' && fx.busy && skip()} />

<div class="overlay">
	{#each washes as w (w.id)}
		{#if w.kind === 'wash'}
			<div class="wash {w.tone}" style="--dur: {w.dur}ms">
				{#if w.tone === 'win'}
					<span class="rays"></span>
					{#each SPARKS as s, i (i)}
						<span class="spark h{s.h}" style="left: {s.x}%; --fall: {s.d}ms; --wait: {s.w}ms; --size: {s.s}px"></span>
					{/each}
				{/if}
			</div>
		{/if}
	{/each}

	{#if banners.length > 0}
		<div class="banners">
			{#each banners as b (b.id)}
				<div class="banner {b.tone}" style={toneStyle(b)} aria-hidden="true">
					<svg viewBox="0 0 24 24" class="icon" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
						<path d={ICONS[b.tone]} />
					</svg>
					<div class="text">
						<p class="title">{b.title}</p>
						{#if b.detail}<p class="detail">{b.detail}</p>{/if}
						{#if b.steps.length > 0}
							<ol class="steps">
								{#each b.steps as step, i (step)}
									<li style="--at: {b.marks[i] ?? 0}ms"><span>{i + 1}</span>{step}</li>
								{/each}
							</ol>
						{/if}
					</div>
				</div>
			{/each}
		</div>
	{/if}

	{#if showHud}
		<div class="hud" class:bump aria-hidden="true">
			<span class="hud-label">Outbreaks</span>
			<span class="pips">
				{#each Array.from({ length: 8 }, (_, i) => i) as i (i)}
					<i class:on={i < outbreaks} class:latest={i === outbreaks - 1}></i>
				{/each}
			</span>
			<b>{outbreaks}/8</b>
		</div>
	{/if}

	{#if showSkip}
		<button type="button" class="skip" onclick={skip}>Skip animation <kbd>Esc</kbd></button>
	{/if}

	<p class="sr-only" aria-live="polite">{announce}</p>
</div>

<style>
	.overlay {
		position: absolute;
		inset: 0;
		z-index: 3;
		pointer-events: none;
		overflow: hidden;
		border-radius: inherit;
	}

	.sr-only {
		position: absolute;
		width: 1px;
		height: 1px;
		margin: -1px;
		padding: 0;
		overflow: hidden;
		clip-path: inset(50%);
		white-space: nowrap;
		border: 0;
	}

	.wash {
		position: absolute;
		inset: 0;
		animation: wash var(--dur) ease-in-out both;
	}

	.wash.epidemic {
		background:
			radial-gradient(ellipse at 50% 50%, transparent 34%, rgba(224, 70, 61, 0.55) 100%),
			rgba(224, 70, 61, 0.1);
		animation-name: wash-throb;
	}

	.wash.loss {
		background:
			radial-gradient(ellipse at 50% 45%, transparent 18%, rgba(8, 14, 26, 0.7) 100%),
			rgba(70, 92, 128, 0.32);
	}

	.wash.win {
		background: radial-gradient(ellipse at 50% 40%, rgba(255, 226, 140, 0.3), transparent 70%);
	}

	.rays {
		position: absolute;
		left: 50%;
		top: 40%;
		width: 220%;
		aspect-ratio: 1;
		translate: -50% -50%;
		background: repeating-conic-gradient(from 0deg, rgba(255, 226, 140, 0.2) 0 6deg, transparent 6deg 18deg);
		mask-image: radial-gradient(circle, #000 0, transparent 52%);
		animation: rays calc(var(--dur) * 1.4) linear both;
	}

	.spark {
		position: absolute;
		top: -12px;
		width: var(--size);
		height: var(--size);
		border-radius: 2px;
		opacity: 0;
		animation: fall var(--fall) var(--wait) ease-in both;
	}

	.spark.h0 {
		background: #f4c95d;
	}

	.spark.h1 {
		background: #fff3cc;
	}

	.spark.h2 {
		background: #e86a5c;
	}

	.banners {
		position: absolute;
		inset: 12% 0 auto;
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: 0.6rem;
		padding: 0 0.75rem;
	}

	.banner {
		--tone: var(--accent);
		display: flex;
		align-items: center;
		gap: 0.9rem;
		max-width: min(32rem, 100%);
		padding: 0.8rem 1.3rem 0.8rem 1rem;
		border-radius: 16px;
		border: 1px solid color-mix(in srgb, var(--tone) 60%, transparent);
		background:
			linear-gradient(100deg, color-mix(in srgb, var(--tone) 26%, transparent), transparent 70%),
			color-mix(in srgb, var(--panel, #141c28) 92%, #000);
		color: var(--fg);
		box-shadow:
			0 14px 40px rgba(0, 0, 0, 0.45),
			0 0 0 1px rgba(255, 255, 255, 0.04) inset,
			0 0 36px color-mix(in srgb, var(--tone) 40%, transparent);
		animation: banner var(--dur) cubic-bezier(0.2, 0.8, 0.25, 1) both;
	}

	.icon {
		flex: none;
		width: 2.6rem;
		height: 2.6rem;
		padding: 0.5rem;
		border-radius: 50%;
		color: #0d1420;
		background: var(--tone);
		box-shadow: 0 0 18px color-mix(in srgb, var(--tone) 70%, transparent);
	}

	.text {
		min-width: 0;
	}

	.title {
		margin: 0;
		font-size: clamp(1.25rem, 4.2vw, 1.9rem);
		font-weight: 800;
		letter-spacing: 0.01em;
		line-height: 1.1;
	}

	.detail {
		margin: 0.2rem 0 0;
		font-size: 0.92rem;
		color: var(--muted);
	}

	.steps {
		display: flex;
		flex-wrap: wrap;
		gap: 0.35rem;
		margin: 0.55rem 0 0;
		padding: 0;
		list-style: none;
	}

	.steps li {
		display: inline-flex;
		align-items: center;
		gap: 0.35rem;
		padding: 0.15rem 0.6rem 0.15rem 0.2rem;
		border-radius: 999px;
		font-size: 0.82rem;
		font-weight: 700;
		background: var(--tone);
		color: #0d1420;
		animation: lit 380ms var(--at) ease-out both;
	}

	.steps li span {
		display: grid;
		place-items: center;
		width: 1.2rem;
		height: 1.2rem;
		border-radius: 50%;
		font-size: 0.7rem;
		background: rgba(255, 255, 255, 0.55);
	}

	.hud {
		position: absolute;
		top: 0.7rem;
		right: 0.7rem;
		display: flex;
		align-items: center;
		gap: 0.5rem;
		padding: 0.35rem 0.7rem;
		border-radius: 999px;
		font-size: 0.78rem;
		color: var(--fg);
		background: color-mix(in srgb, var(--panel, #141c28) 90%, #000);
		border: 1px solid color-mix(in srgb, var(--bad, #ef4a43) 55%, transparent);
		box-shadow: 0 6px 18px rgba(0, 0, 0, 0.35);
	}

	.hud-label {
		font-weight: 700;
		letter-spacing: 0.05em;
		text-transform: uppercase;
		color: var(--muted);
	}

	.pips {
		display: inline-flex;
		gap: 3px;
	}

	.pips i {
		width: 0.62rem;
		height: 0.62rem;
		border-radius: 50%;
		border: 1px solid color-mix(in srgb, var(--bad, #ef4a43) 70%, transparent);
	}

	.pips i.on {
		background: var(--bad, #ef4a43);
	}

	.bump .pips i.latest {
		animation: bump 900ms ease-out both;
	}

	.skip {
		position: absolute;
		right: 0.7rem;
		bottom: 0.7rem;
		pointer-events: auto;
		display: inline-flex;
		align-items: center;
		gap: 0.5rem;
		padding: 0.4rem 0.8rem;
		border-radius: 999px;
		font: inherit;
		font-size: 0.82rem;
		font-weight: 600;
		color: var(--fg);
		background: color-mix(in srgb, var(--panel, #141c28) 92%, #000);
		border: 1px solid var(--border);
		cursor: pointer;
		animation: fade 240ms ease-out both;
	}

	.skip:hover {
		border-color: var(--accent);
	}

	.skip:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}

	kbd {
		font: inherit;
		font-size: 0.7rem;
		padding: 0 0.35rem;
		border-radius: 4px;
		border: 1px solid var(--border);
		color: var(--muted);
	}

	@keyframes wash {
		0% {
			opacity: 0;
		}
		18%,
		70% {
			opacity: 1;
		}
		100% {
			opacity: 0;
		}
	}

	@keyframes wash-throb {
		0% {
			opacity: 0;
		}
		14% {
			opacity: 1;
		}
		30% {
			opacity: 0.55;
		}
		46% {
			opacity: 1;
		}
		100% {
			opacity: 0;
		}
	}

	@keyframes rays {
		from {
			opacity: 0;
			transform: rotate(0);
		}
		20% {
			opacity: 1;
		}
		to {
			opacity: 0;
			transform: rotate(40deg);
		}
	}

	@keyframes fall {
		0% {
			opacity: 0;
			transform: translateY(0) rotate(0);
		}
		12% {
			opacity: 1;
		}
		100% {
			opacity: 0;
			transform: translateY(420px) rotate(320deg);
		}
	}

	@keyframes banner {
		0% {
			opacity: 0;
			transform: translateY(-14px) scale(0.93);
		}
		9%,
		86% {
			opacity: 1;
			transform: none;
		}
		100% {
			opacity: 0;
			transform: translateY(-8px) scale(0.98);
		}
	}

	@keyframes lit {
		from {
			opacity: 0.3;
			transform: scale(0.9);
			filter: saturate(0.2);
		}
	}

	@keyframes bump {
		0% {
			transform: scale(2.4);
			box-shadow: 0 0 0 0 var(--bad, #ef4a43);
		}
		100% {
			transform: scale(1);
			box-shadow: 0 0 0 8px transparent;
		}
	}

	@keyframes fade {
		from {
			opacity: 0;
		}
	}
</style>
