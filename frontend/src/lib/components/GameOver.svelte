<script lang="ts">
	import type { Snippet } from 'svelte';
	import { COLORS } from '#lib/play/types.ts';
	import { DISEASES, lossText, markerPath } from '#lib/game/info.ts';
	import { settled } from '#lib/fx/settled.svelte.ts';
	import type { CureStatus, Outcome, PlayerView } from '#lib/play/types.ts';

	interface Props {
		outcome: Outcome;
		view: PlayerView;
		children?: Snippet;
	}

	let { outcome, view, children }: Props = $props();

	const reveal = settled(() => true);
	const won = $derived(outcome === 'Won');
	const headline = $derived(
		outcome === 'Won' ? 'All four diseases are cured. The world is safe.' : lossText(outcome.Lost.reason)
	);
	const curedCount = $derived(view.cures.filter((c) => c !== 'Uncured').length);

	const CURE_LABEL: Record<CureStatus, string> = {
		Uncured: 'Not cured',
		Cured: 'Cured',
		Eradicated: 'Eradicated'
	};
</script>

<section class="over" class:won class:lost={!won} aria-label="Game result">
	<p class="sr-only" role="status">
		{#if reveal.ready}{won ? 'Victory' : 'Defeat'}. {headline}{/if}
	</p>

	{#if reveal.ready}
		<div class="open">
			<div class="inner">
				<article class="card">
					{#if won}<div class="rays" aria-hidden="true"></div>{/if}

					<div class="hero">
						<svg class="emblem" viewBox="0 0 96 96" aria-hidden="true">
							{#if won}
								<defs>
									<radialGradient id="go-gold" cx="34%" cy="28%" r="85%">
										<stop offset="0" stop-color="#fff3c4" />
										<stop offset="0.5" stop-color="#f6c454" />
										<stop offset="1" stop-color="#a86a06" />
									</radialGradient>
								</defs>
								<circle cx="48" cy="48" r="45" fill="url(#go-gold)" />
								<circle cx="48" cy="48" r="38" fill="none" stroke="#5a3a00" stroke-opacity="0.45" stroke-width="1.6" />
								<g fill="none" stroke="#5a3a00" stroke-opacity="0.3" stroke-width="1.4">
									<ellipse cx="48" cy="48" rx="15" ry="38" />
									<path d="M10 48h76M16 31h64M16 65h64" />
								</g>
								<path
									d="M30 49l13 13 24-27"
									fill="none"
									stroke="#fff3c4"
									stroke-opacity="0.6"
									stroke-width="10"
									stroke-linecap="round"
									stroke-linejoin="round"
								/>
								<path
									d="M30 49l13 13 24-27"
									fill="none"
									stroke="#3a2400"
									stroke-width="6.5"
									stroke-linecap="round"
									stroke-linejoin="round"
								/>
							{:else}
								<defs>
									<linearGradient id="go-slate" x1="0" y1="0" x2="0.6" y2="1">
										<stop offset="0" stop-color="#47546b" />
										<stop offset="1" stop-color="#141a28" />
									</linearGradient>
								</defs>
								<path d="M48 4l38 22v44L48 92 10 70V26z" fill="url(#go-slate)" stroke="#ff7468" stroke-opacity="0.85" stroke-width="2.5" stroke-linejoin="round" />
								<path d="M48 14l29 17v34L48 82 19 65V31z" fill="none" stroke="#ffffff" stroke-opacity="0.12" stroke-width="1.5" />
								<path
									d="M48 4l-7 25 13 11-12 15 9 12-5 25"
									fill="none"
									stroke="#080b12"
									stroke-width="4.5"
									stroke-linecap="round"
									stroke-linejoin="round"
								/>
								<path
									d="M48 4l-7 25 13 11-12 15 9 12-5 25"
									fill="none"
									stroke="#ff7468"
									stroke-opacity="0.55"
									stroke-width="1.4"
									stroke-linecap="round"
									stroke-linejoin="round"
								/>
							{/if}
						</svg>
						<div class="words">
							<p class="kicker">{won ? 'Mission complete' : 'Mission failed'}</p>
							<h2>{won ? 'Victory' : 'Defeat'}</h2>
							<p class="headline">{headline}</p>
						</div>
					</div>

					<div class="facts">
						<ul class="cures" aria-label="Cures, {curedCount} of 4 found">
							{#each COLORS as color, i (color)}
								{@const d = DISEASES[color]}
								{@const status = view.cures[i]}
								<li class="cure" class:got={status !== 'Uncured'} style="--i: {i}">
									<svg viewBox="0 0 28 28" width="28" height="28" aria-hidden="true">
										<path
											d={markerPath(d.shape, 14, 14, 11)}
											fill={d.cssVar}
											stroke="rgba(0,0,0,0.45)"
											stroke-width="1.2"
											stroke-linejoin="round"
										/>
										<text x="14" y="18.6" text-anchor="middle" font-size="12" font-weight="800" fill={d.ink}>{d.letter}</text>
									</svg>
									<span class="cure-text">
										<strong>{d.name}</strong>
										<small>{CURE_LABEL[status]}</small>
									</span>
								</li>
							{/each}
						</ul>

						<dl class="stats">
							<div class="stat" style="--i: 4">
								<dt>Turns</dt>
								<dd>{view.turn_number}</dd>
							</div>
							<div class="stat" style="--i: 5">
								<dt>Outbreaks</dt>
								<dd>
									{view.outbreaks}<small>/8</small>
									<span class="pips" aria-hidden="true">
										{#each Array.from({ length: 8 }, (_, n) => n) as n (n)}
											<span class="pip" class:on={n < view.outbreaks}></span>
										{/each}
									</span>
								</dd>
							</div>
							<div class="stat" style="--i: 6">
								<dt>Epidemics</dt>
								<dd>{view.epidemics_drawn}<small>/{view.epidemics_total}</small></dd>
							</div>
							<div class="stat" style="--i: 7">
								<dt>Difficulty</dt>
								<dd class="word">{view.difficulty}</dd>
							</div>
						</dl>
					</div>

					{#if children}
						<div class="actions">{@render children()}</div>
					{/if}
				</article>
			</div>
		</div>
	{/if}
</section>

<style>
	.over {
		--go-a: var(--accent);
		--go-text: var(--accent-text);
		--go-wash:
			radial-gradient(120% 140% at 12% 0%, color-mix(in srgb, #f6c454 26%, transparent), transparent 55%),
			radial-gradient(90% 120% at 100% 100%, color-mix(in srgb, var(--good) 16%, transparent), transparent 60%);
		margin: 0;
	}

	.over.lost {
		--go-a: var(--bad);
		--go-text: var(--bad);
		--go-wash:
			radial-gradient(120% 140% at 12% 0%, color-mix(in srgb, var(--bad) 20%, transparent), transparent 55%),
			linear-gradient(180deg, color-mix(in srgb, #7d8aa6 10%, transparent), transparent);
	}

	.open {
		display: grid;
		grid-template-rows: 1fr;
		animation: go-open 520ms var(--ease) both;
	}

	.inner {
		min-height: 0;
		overflow: hidden;
		padding: 2px;
		margin: -2px;
	}

	.card {
		position: relative;
		isolation: isolate;
		overflow: hidden;
		display: grid;
		gap: 1.1rem 1.8rem;
		padding: 1.25rem 1.4rem;
		border: 1px solid color-mix(in srgb, var(--go-a) 55%, var(--border));
		border-radius: var(--radius-lg);
		background: var(--go-wash), var(--panel);
		box-shadow:
			inset 0 1px 0 color-mix(in srgb, #fff 14%, transparent),
			inset 0 0 40px color-mix(in srgb, var(--go-a) 10%, transparent);
		animation: go-rise 620ms 140ms var(--ease) both;
	}

	.rays {
		position: absolute;
		left: -380px;
		top: -370px;
		width: 900px;
		height: 900px;
		z-index: -1;
		pointer-events: none;
		background: repeating-conic-gradient(
			from 0deg,
			color-mix(in srgb, #ffe9a6 32%, transparent) 0deg 6deg,
			transparent 6deg 20deg
		);
		-webkit-mask-image: radial-gradient(closest-side, #000 0%, transparent 100%);
		mask-image: radial-gradient(closest-side, #000 0%, transparent 100%);
		will-change: transform;
		animation: go-rays 9s ease-out both;
	}

	:global(:root[data-theme='light']) .rays {
		background: repeating-conic-gradient(
			from 0deg,
			color-mix(in srgb, #e8a812 30%, transparent) 0deg 6deg,
			transparent 6deg 20deg
		);
	}

	.hero {
		display: flex;
		align-items: center;
		gap: 1.1rem;
		min-width: 0;
	}

	.emblem {
		flex: none;
		width: clamp(64px, 12vw, 96px);
		height: auto;
		filter: drop-shadow(0 6px 14px color-mix(in srgb, var(--go-a) 40%, transparent));
		animation: go-pop 700ms 260ms var(--ease-spring) both;
	}

	.words {
		min-width: 0;
	}

	.kicker {
		margin: 0 0 0.1rem;
		font-size: 0.72rem;
		font-weight: 700;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--muted);
	}

	h2 {
		margin: 0 0 0.25rem !important;
		font-family: var(--font-display);
		font-size: clamp(2rem, 6vw, 3rem) !important;
		line-height: 1 !important;
		font-weight: 700;
		letter-spacing: -0.01em !important;
		text-transform: none !important;
		color: var(--go-text) !important;
	}

	.headline {
		margin: 0;
		font-size: 1.05rem;
		font-weight: 600;
		line-height: 1.35;
	}

	.facts {
		display: grid;
		gap: 0.8rem;
		align-content: center;
		min-width: 0;
	}

	/* Chips and tiles reflow to fewer columns instead of shrinking below their text. */
	.cures {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(min(100%, 7.2rem), 1fr));
		gap: 0.5rem;
		margin: 0;
		padding: 0;
		list-style: none;
	}

	.cure {
		display: flex;
		align-items: center;
		gap: 0.45rem;
		min-width: 0;
		padding: 0.4rem 0.5rem;
		border: 1px solid var(--border);
		border-radius: var(--radius-sm);
		background: color-mix(in srgb, var(--panel-2) 70%, transparent);
		opacity: 0.72;
		animation: go-fade 420ms calc(380ms + var(--i) * 70ms) var(--ease) both;
	}

	.cure.got {
		opacity: 1;
		border-color: color-mix(in srgb, var(--go-a) 45%, var(--border));
	}

	.cure svg {
		flex: none;
	}

	.cure-text {
		display: grid;
		min-width: 0;
		line-height: 1.15;
	}

	.cure-text strong,
	.cure-text small {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.cure-text strong {
		font-size: 0.86rem;
	}

	.cure-text small {
		font-size: 0.7rem;
		color: var(--muted);
	}

	.cure.got .cure-text small {
		color: var(--fg);
	}

	.stats {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(min(100%, 6.8rem), 1fr));
		gap: 0.5rem;
		margin: 0;
	}

	.stat {
		min-width: 0;
		padding: 0.45rem 0.6rem 0.5rem;
		border-radius: var(--radius-sm);
		background: color-mix(in srgb, var(--bg-deep) 38%, transparent);
		border: 1px solid color-mix(in srgb, var(--border) 70%, transparent);
		animation: go-fade 420ms calc(380ms + var(--i) * 70ms) var(--ease) both;
	}

	dt {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		font-size: 0.66rem;
		font-weight: 700;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		color: var(--muted);
	}

	dd {
		margin: 0.1rem 0 0;
		font-family: var(--font-display);
		font-size: 1.5rem;
		font-weight: 700;
		line-height: 1.1;
		font-variant-numeric: tabular-nums;
	}

	dd.word {
		overflow-wrap: anywhere;
		font-size: 1.05rem;
		line-height: 1.7;
	}

	dd small {
		margin-left: 0.1rem;
		font-size: 0.8rem;
		font-weight: 600;
		color: var(--muted);
	}

	.pips {
		display: flex;
		gap: 2px;
		margin-top: 0.3rem;
	}

	.pip {
		flex: 1;
		height: 4px;
		border-radius: 2px;
		background: color-mix(in srgb, var(--muted) 30%, transparent);
	}

	.pip.on {
		background: var(--bad);
	}

	.actions {
		grid-column: 1 / -1;
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
		padding-top: 0.15rem;
		animation: go-fade 420ms 900ms var(--ease) both;
	}

	@media (min-width: 900px) {
		.card {
			grid-template-columns: minmax(0, 1fr) minmax(0, 1.05fr);
		}
	}

	@media (max-width: 520px) {
		.card {
			padding: 1rem;
		}
	}

	@keyframes go-open {
		from {
			grid-template-rows: 0fr;
		}
		to {
			grid-template-rows: 1fr;
		}
	}

	@keyframes go-rise {
		from {
			opacity: 0;
			transform: translateY(16px) scale(0.985);
		}
		to {
			opacity: 1;
			transform: none;
		}
	}

	@keyframes go-pop {
		from {
			opacity: 0;
			transform: scale(0.6) rotate(-8deg);
		}
		to {
			opacity: 1;
			transform: none;
		}
	}

	@keyframes go-fade {
		from {
			opacity: 0;
			transform: translateY(6px);
		}
	}

	@keyframes go-rays {
		from {
			opacity: 0;
			transform: rotate(-24deg);
		}
		20% {
			opacity: 1;
		}
		to {
			opacity: 0.85;
			transform: rotate(16deg);
		}
	}
</style>
