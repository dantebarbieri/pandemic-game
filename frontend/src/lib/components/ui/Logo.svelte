<script lang="ts">
	interface Props {
		size?: number;
		/** Draw the rounded dark tile behind the mark (favicon style). */
		tile?: boolean;
		title?: string;
	}

	let { size = 28, tile = false, title }: Props = $props();

	const uid = $props.id();
</script>

<svg
	viewBox="0 0 64 64"
	width={size}
	height={size}
	role={title ? 'img' : undefined}
	aria-label={title}
	aria-hidden={title ? undefined : 'true'}
	class="logo"
>
	<defs>
		<linearGradient id="{uid}-ring" x1="0" y1="0" x2="0" y2="1">
			<stop offset="0" stop-color="var(--accent-hi)" />
			<stop offset="1" stop-color="var(--accent)" />
		</linearGradient>
		<radialGradient id="{uid}-tile" cx="50%" cy="30%" r="80%">
			<stop offset="0" stop-color="#1d2b3f" />
			<stop offset="1" stop-color="#0a0f16" />
		</radialGradient>
	</defs>
	{#if tile}<rect width="64" height="64" rx="14" fill="url(#{uid}-tile)" />{/if}
	<circle cx="32" cy="32" r="22" fill="none" stroke="url(#{uid}-ring)" stroke-width="3.2" />
	<g fill="none" stroke="var(--accent)" stroke-opacity="0.38" stroke-width="1.4" stroke-linecap="round">
		<ellipse cx="32" cy="32" rx="9" ry="22" />
		<path d="M11 32h42M13 21h38M13 43h38" />
	</g>
	<path
		d="M32 32L21 20M32 32L45 24M32 32L40 46"
		stroke="var(--fg-strong)"
		stroke-opacity="0.75"
		stroke-width="2"
		stroke-linecap="round"
		fill="none"
	/>
	<g stroke="var(--cube-stroke)" stroke-width="1.5">
		<circle cx="21" cy="20" r="4" fill="var(--disease-blue)" />
		<circle cx="45" cy="24" r="4" fill="var(--disease-yellow)" />
		<circle cx="40" cy="46" r="4" fill="var(--disease-black)" />
		<circle cx="32" cy="32" r="6.5" fill="var(--disease-red)" />
	</g>
	<circle cx="30.3" cy="29.8" r="2" fill="#fff" opacity="0.35" />
</svg>

<style>
	.logo {
		flex: none;
		display: block;
	}
</style>
