<svelte:options namespace="svg" />

<script lang="ts">
	import { LAND_PATH } from '#lib/game/land.ts';
	import { COLORS } from '#lib/play/types.ts';
	import { MAP_HEIGHT, MAP_WIDTH } from '#lib/game/map.ts';
</script>

<defs>
	<linearGradient id="fxm-sea" x1="0" y1="0" x2="0" y2="1">
		<stop offset="0" style="stop-color: var(--fx-sea-a)" />
		<stop offset="1" style="stop-color: var(--fx-sea-b)" />
	</linearGradient>
	<radialGradient id="fxm-sea-glow" cx="0.5" cy="0.42" r="0.62">
		<stop offset="0" style="stop-color: var(--fx-sea-glow)" stop-opacity="0.55" />
		<stop offset="1" style="stop-color: var(--fx-sea-glow)" stop-opacity="0" />
	</radialGradient>
	<linearGradient id="fxm-land" x1="0" y1="0" x2="0" y2="1">
		<stop offset="0" style="stop-color: var(--fx-land-hi)" />
		<stop offset="1" style="stop-color: var(--fx-land)" />
	</linearGradient>
	<radialGradient id="fxm-vignette" cx="0.5" cy="0.5" r="0.75">
		<stop offset="0.6" style="stop-color: var(--fx-vignette)" stop-opacity="0" />
		<stop offset="1" style="stop-color: var(--fx-vignette)" stop-opacity="1" />
	</radialGradient>
	{#each COLORS as color (color)}
		<radialGradient id="fxm-glow-{color.toLowerCase()}">
			<stop offset="0" style="stop-color: var(--fx-{color.toLowerCase()})" stop-opacity="0.5" />
			<stop offset="0.55" style="stop-color: var(--fx-{color.toLowerCase()})" stop-opacity="0.14" />
			<stop offset="1" style="stop-color: var(--fx-{color.toLowerCase()})" stop-opacity="0" />
		</radialGradient>
		<radialGradient id="fxm-flash-{color.toLowerCase()}">
			<stop offset="0" stop-color="#fff" stop-opacity="0.95" />
			<stop offset="0.35" style="stop-color: var(--fx-{color.toLowerCase()})" stop-opacity="0.7" />
			<stop offset="1" style="stop-color: var(--fx-{color.toLowerCase()})" stop-opacity="0" />
		</radialGradient>
	{/each}
	<clipPath id="fxm-land-clip">
		<path d={LAND_PATH} />
	</clipPath>
	<clipPath id="fxm-frame">
		<rect width={MAP_WIDTH} height={MAP_HEIGHT} />
	</clipPath>
</defs>
