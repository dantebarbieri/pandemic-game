<svelte:options namespace="svg" />

<script lang="ts">
	import { ROLE_INFO } from '#lib/game/info.ts';
	import type { Role } from '#lib/play/types.ts';

	interface Props {
		role: Role;
		seat: number;
		x?: number;
		y?: number;
		/** The pawn belongs to whoever is looking. */
		you?: boolean;
		/** It is this pawn's turn. */
		active?: boolean;
		/** Drawn mid-flight: a little larger, with a deeper shadow. */
		lifted?: boolean;
	}

	let { role, seat, x = 0, y = 0, you = false, active = false, lifted = false }: Props = $props();

	const info = $derived(ROLE_INFO[role]);
</script>

<g transform="translate({x} {y}) scale(1.3)">
	<g class="pawn" class:lifted>
		<ellipse class="shadow" cx="0" cy={lifted ? 12.5 : 9.6} rx={lifted ? 5.5 : 7.5} ry={lifted ? 1.6 : 2.2} />
		{#if active}
			<ellipse class="turn" cx="0" cy="9.4" rx="9.5" ry="3.2" />
		{/if}
		<path
			d="M-2.7 -3.3C-2.7 -0.4 -6.3 0.3 -7 3.6C-7.2 5.8 -6.3 8.8 -4.8 8.8H4.8C6.3 8.8 7.2 5.8 7 3.6C6.3 0.3 2.7 -0.4 2.7 -3.3Z"
			fill={info.fill}
			stroke={you ? 'var(--accent)' : '#0d131c'}
			stroke-width={you ? 1.9 : 1.2}
			stroke-linejoin="round"
		/>
		<circle cx="0" cy="-7.1" r="4.4" fill={info.fill} stroke={you ? 'var(--accent)' : '#0d131c'} stroke-width={you ? 1.9 : 1.2} />
		<path d="M-3 -9.2A3.4 3.4 0 0 1 0.6 -10.6" fill="none" stroke="#fff" stroke-width="1.1" stroke-linecap="round" opacity="0.55" />
		<text y="6.4" text-anchor="middle" class="seat" fill={info.text}>{seat + 1}</text>
	</g>
</g>

<style>
	.pawn {
		transform-box: fill-box;
		transform-origin: center bottom;
	}

	.lifted {
		transform: scale(1.22);
	}

	.shadow {
		fill: #000;
		opacity: 0.4;
	}

	.turn {
		fill: none;
		stroke: var(--accent);
		stroke-width: 1.5;
		transform-box: fill-box;
		transform-origin: center;
		animation: turn-pulse 1.9s ease-out infinite;
	}

	.seat {
		font-size: 7.4px;
		font-weight: 800;
		pointer-events: none;
	}

	@keyframes turn-pulse {
		0% {
			opacity: 0.95;
			transform: scale(0.8);
		}
		100% {
			opacity: 0;
			transform: scale(1.7);
		}
	}
</style>
