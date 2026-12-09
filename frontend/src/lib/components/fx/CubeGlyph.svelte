<svelte:options namespace="svg" />

<script lang="ts">
	import { DISEASES, markerPath } from '#lib/game/info.ts';
	import type { Color } from '#lib/play/types.ts';

	interface Props {
		color: Color;
		x?: number;
		y?: number;
		size?: number;
		/** Plays the drop-in; set while the placement effect is running. */
		dropping?: boolean;
	}

	let { color, x = 0, y = 0, size = 11, dropping = false }: Props = $props();

	const info = $derived(DISEASES[color]);
	const h = $derived(size / 2);
</script>

<g transform="translate({x} {y})">
	<g class="cube" class:dropping>
		<rect x={-h} y={-h + 1.2} width={size} height={size} rx="2.2" class="shadow" />
		<rect x={-h} y={-h} width={size} height={size} rx="2.2" fill={info.cssVar} stroke="var(--cube-stroke)" stroke-width="1" />
		<rect x={-h + 1} y={-h + 1} width={size - 2} height={(size - 2) * 0.42} rx="1.2" fill="#fff" opacity="0.3" />
		<path d={markerPath(info.shape, 0, 0.9, 1.9)} fill={info.ink} opacity="0.92" />
	</g>
</g>

<style>
	.cube {
		transform-box: fill-box;
		transform-origin: center bottom;
	}

	.shadow {
		fill: #000;
		opacity: 0.3;
	}

	.dropping {
		animation: cube-drop 480ms cubic-bezier(0.3, 0, 0.3, 1) both;
	}

	@keyframes cube-drop {
		0% {
			opacity: 0;
			transform: translateY(-30px) scale(1.3);
		}
		50% {
			opacity: 1;
			transform: translateY(0) scale(1.02, 0.86);
		}
		70% {
			transform: translateY(-3px) scale(0.98, 1.06);
		}
		100% {
			transform: translateY(0) scale(1);
		}
	}
</style>
