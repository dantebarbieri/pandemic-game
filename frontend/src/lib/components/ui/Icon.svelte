<script lang="ts">
	import { ICONS, type IconName } from '#lib/art/icons.ts';

	interface Props {
		name: IconName;
		size?: number | string;
		stroke?: number;
		label?: string;
	}

	let { name, size = 18, stroke = 2, label }: Props = $props();
</script>

<svg
	class="icon"
	width={size}
	height={size}
	viewBox="0 0 24 24"
	fill="none"
	stroke="currentColor"
	stroke-width={stroke}
	stroke-linecap="round"
	stroke-linejoin="round"
	role={label ? 'img' : undefined}
	aria-label={label}
	aria-hidden={label ? undefined : 'true'}
>
	<!-- static art strings from icons.ts, never user text -->
	{@html ICONS[name]}
</svg>

<style>
	.icon {
		flex: none;
		display: inline-block;
		vertical-align: middle;
		overflow: visible;
	}
</style>
