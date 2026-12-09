<script lang="ts">
	import { DISEASES, markerPath } from '#lib/game/info.ts';
	import type { Color } from '#lib/play/types.ts';

	interface Props {
		color: Color;
		size?: number;
		letter?: boolean;
	}

	let { color, size = 16, letter = true }: Props = $props();
	const info = $derived(DISEASES[color]);
</script>

<svg width={size} height={size} viewBox="-12 -12 24 24" role="img" aria-label="{info.name} disease" class="mark">
	<path d={markerPath(info.shape, 0, 0, 9.5)} fill={info.cssVar} stroke="var(--cube-stroke)" stroke-width="1.6" />
	<path d={markerPath(info.shape, -1, -2.2, 6)} fill="#fff" opacity="0.2" />
	{#if letter}
		<text y="3.4" text-anchor="middle" font-size="9.5" font-weight="800" fill={info.ink}>{info.letter}</text>
	{/if}
</svg>

<style>
	.mark {
		flex: none;
		vertical-align: middle;
	}
</style>
