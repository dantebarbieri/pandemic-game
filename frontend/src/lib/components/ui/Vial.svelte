<script lang="ts">
	import { DISEASES } from '#lib/game/info.ts';
	import type { Color, CureStatus } from '#lib/play/types.ts';

	interface Props {
		color: Color;
		status: CureStatus;
		/** Pixel height of the vial. */
		size?: number;
	}

	let { color, status, size = 54 }: Props = $props();

	const uid = $props.id();
	const info = $derived(DISEASES[color]);
	const level = $derived(status === 'Uncured' ? 0 : status === 'Cured' ? 0.68 : 1);
</script>

<svg
	class="vial {status.toLowerCase()}"
	style="--hi:{info.hi};--lo:{info.lo};--level:{level};height:{size}px"
	viewBox="0 0 40 64"
	aria-hidden="true"
	focusable="false"
>
	<defs>
		<clipPath id="inner-{uid}">
			<path d="M13 10h14v38a7 7 0 0 1-14 0z" />
		</clipPath>
	</defs>

	<g class="glow-wrap">
		<g clip-path="url(#inner-{uid})">
			<rect class="back" x="10" y="8" width="20" height="56" />
			<g class="liquid">
				<rect class="fill" x="10" y="8" width="20" height="56" />
				<path class="wave" d="M10 10q5-3 10 0t10 0v-6h-20z" />
				<circle class="bubble b1" cx="18" cy="46" r="1.6" />
				<circle class="bubble b2" cx="23" cy="38" r="1.1" />
				<circle class="bubble b3" cx="20" cy="30" r="0.8" />
			</g>
			<rect class="sheen" x="15" y="12" width="3" height="40" rx="1.5" />
		</g>
		<path class="glass" d="M13 10h14v38a7 7 0 0 1-14 0z" />
		<path class="rim" d="M10 10h20" />
		<path class="ticks" d="M13 22h4M13 30h3M13 38h4" />
		<rect class="cork" x="14" y="3" width="12" height="6" rx="2" />
	</g>

	{#if status === 'Eradicated'}
		<g class="seal" transform="translate(29 46)">
			<circle r="8.5" />
			<circle class="ring" r="6.4" />
			<path d="m-3.4 0.3 2.4 2.5 4.6-5.3" />
		</g>
	{/if}
</svg>

<style>
	.vial {
		display: block;
		width: auto;
		overflow: visible;
	}

	.back {
		fill: color-mix(in srgb, var(--fg) 7%, transparent);
	}

	.fill {
		fill: var(--lo);
	}

	.wave {
		fill: var(--hi);
		opacity: 0.85;
	}

	.liquid {
		transform-box: fill-box;
		transform-origin: 50% 100%;
		transform: scaleY(var(--level));
		transition: transform 0.9s var(--ease);
	}

	.bubble {
		fill: rgba(255, 255, 255, 0.55);
		opacity: 0;
	}

	.cured .bubble,
	.eradicated .bubble {
		opacity: 1;
		animation: bubble 3.4s ease-in-out infinite;
	}

	.b2 {
		animation-delay: -1.2s;
	}

	.b3 {
		animation-delay: -2.2s;
	}

	.sheen {
		fill: rgba(255, 255, 255, 0.28);
	}

	.glass {
		fill: none;
		stroke: color-mix(in srgb, var(--fg) 55%, transparent);
		stroke-width: 1.8;
		stroke-linejoin: round;
	}

	.rim {
		stroke: color-mix(in srgb, var(--fg) 65%, transparent);
		stroke-width: 2.4;
		stroke-linecap: round;
	}

	.ticks {
		stroke: color-mix(in srgb, var(--fg) 35%, transparent);
		stroke-width: 1.2;
		stroke-linecap: round;
	}

	.cork {
		fill: color-mix(in srgb, var(--muted) 65%, var(--panel-3));
		stroke: color-mix(in srgb, var(--fg) 35%, transparent);
		stroke-width: 1;
	}

	.cured .glow-wrap {
		filter: drop-shadow(0 0 5px color-mix(in srgb, var(--hi) 70%, transparent));
	}

	.eradicated .glow-wrap {
		filter: drop-shadow(0 0 7px color-mix(in srgb, var(--hi) 85%, transparent));
	}

	.eradicated .cork {
		fill: var(--accent);
	}

	.seal circle:first-child {
		fill: var(--good);
		stroke: var(--panel);
		stroke-width: 1.6;
	}

	.seal .ring {
		fill: none;
		stroke: rgba(255, 255, 255, 0.55);
		stroke-width: 0.8;
		stroke-dasharray: 1.4 1.4;
	}

	.seal path {
		fill: none;
		stroke: #06210f;
		stroke-width: 2.1;
		stroke-linecap: round;
		stroke-linejoin: round;
	}

	/* Uncured: a faint empty tube. */
	.uncured .glass {
		stroke-dasharray: none;
		opacity: 0.8;
	}

	@keyframes bubble {
		0%,
		100% {
			transform: translateY(0);
			opacity: 0.2;
		}
		50% {
			transform: translateY(-5px);
			opacity: 0.8;
		}
	}
</style>
