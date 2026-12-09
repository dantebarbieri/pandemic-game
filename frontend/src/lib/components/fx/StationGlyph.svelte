<svelte:options namespace="svg" />

<script lang="ts">
	interface Props {
		x?: number;
		y?: number;
		/** Plays the stamp-in; set while the build effect is running. */
		stamping?: boolean;
		/** Shrinks away: used for the ghost of a station that has been moved. */
		leaving?: boolean;
	}

	let { x = 0, y = 0, stamping = false, leaving = false }: Props = $props();
</script>

<g transform="translate({x} {y}) scale(0.9)">
	<g class="station" class:stamping class:leaving>
		<circle r="8.6" class="plate" />
		<path d="M-4.6 3.8V-1L0 -4.6L4.6 -1V3.8Z" class="hut" />
		<path d="M-1.3 3.8V0.6H1.3V3.8Z" class="door" />
		<path d="M-5.4 -0.6L0 -5.2L5.4 -0.6" class="roof" />
	</g>
</g>

<style>
	.station {
		transform-box: fill-box;
		transform-origin: center;
	}

	.plate {
		fill: #fbf3d9;
		stroke: #1b2330;
		stroke-width: 1.3;
	}

	.hut {
		fill: #2b4a73;
	}

	.door {
		fill: #fbf3d9;
	}

	.roof {
		fill: none;
		stroke: #c0392b;
		stroke-width: 1.5;
		stroke-linecap: round;
		stroke-linejoin: round;
	}

	.stamping {
		animation: stamp 700ms cubic-bezier(0.2, 0.9, 0.3, 1.2) both;
	}

	.leaving {
		animation: leave 640ms ease-in both;
	}

	@keyframes stamp {
		0% {
			opacity: 0;
			transform: scale(2.6) rotate(-14deg);
		}
		55% {
			opacity: 1;
			transform: scale(0.85) rotate(2deg);
		}
		100% {
			transform: scale(1) rotate(0);
		}
	}

	@keyframes leave {
		to {
			opacity: 0;
			transform: translateY(8px) scale(0.3);
		}
	}
</style>
