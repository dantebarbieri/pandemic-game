<svelte:options namespace="svg" />

<script lang="ts">
	import { COLORS } from '#lib/play/types.ts';

	interface Props {
		/** The land of the active projection; every land layer is a `<use>` of this one path. */
		landPath: string;
		/** The sphere outline (Equal Earth), which clips the vignette. */
		outlinePath?: string | null;
		/** The globe's disc, which clips the vignette and the glow. */
		globe?: { cx: number; cy: number; radius: number } | null;
	}

	let { landPath, outlinePath = null, globe = null }: Props = $props();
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
	<radialGradient id="fxm-globe-sea" cx="0.38" cy="0.34" r="0.78">
		<stop offset="0" style="stop-color: var(--fx-globe-a)" />
		<stop offset="1" style="stop-color: var(--fx-globe-b)" />
	</radialGradient>
	<radialGradient id="fxm-globe-limb" cx="0.5" cy="0.5" r="0.5">
		<stop offset="0.7" style="stop-color: var(--fx-limb)" stop-opacity="0" />
		<stop offset="0.93" style="stop-color: var(--fx-limb)" stop-opacity="0.45" />
		<stop offset="1" style="stop-color: var(--fx-limb)" stop-opacity="0.85" />
	</radialGradient>
	<radialGradient id="fxm-globe-atmo" cx="0.5" cy="0.5" r="0.5">
		<stop offset="0.9" style="stop-color: var(--fx-atmo)" stop-opacity="0.5" />
		<stop offset="0.955" style="stop-color: var(--fx-atmo)" stop-opacity="0.2" />
		<stop offset="1" style="stop-color: var(--fx-atmo)" stop-opacity="0" />
	</radialGradient>
	<radialGradient id="fxm-globe-spec" cx="0.5" cy="0.5" r="0.5">
		<stop offset="0" stop-color="#fff" stop-opacity="0.2" />
		<stop offset="1" stop-color="#fff" stop-opacity="0" />
	</radialGradient>
	<path id="fxm-land-shape" d={landPath} />
	<clipPath id="fxm-land-clip">
		<use href="#fxm-land-shape" />
	</clipPath>
	{#if outlinePath}
		<clipPath id="fxm-sphere-clip">
			<path d={outlinePath} />
		</clipPath>
	{:else if globe}
		<clipPath id="fxm-sphere-clip">
			<circle cx={globe.cx} cy={globe.cy} r={globe.radius} />
		</clipPath>
	{/if}
</defs>
