<script lang="ts">
	import { initialOf, seatColor } from '#lib/game/info.ts';

	interface Props {
		name: string;
		seat: number;
		size?: number;
		/** Draw a dashed empty ring instead of an initial. */
		empty?: boolean;
		/** Small status dot: true = online, false = away. */
		online?: boolean | null;
	}

	let { name, seat, size = 36, empty = false, online = null }: Props = $props();

	const color = $derived(seatColor(seat));
</script>

<span
	class="avatar"
	class:empty
	style:--size="{size}px"
	style:--fill={color.fill}
	style:--ink={color.text}
	aria-hidden="true"
>
	{#if !empty}<span class="ch">{initialOf(name)}</span>{/if}
	{#if online !== null && !empty}<i class="dot" class:off={!online}></i>{/if}
</span>

<style>
	.avatar {
		position: relative;
		flex: none;
		display: inline-grid;
		place-items: center;
		width: var(--size);
		height: var(--size);
		border-radius: 50%;
		background:
			radial-gradient(circle at 32% 26%, color-mix(in srgb, white 38%, transparent), transparent 55%),
			var(--fill);
		color: var(--ink);
		box-shadow:
			inset 0 0 0 2px color-mix(in srgb, black 18%, transparent),
			0 2px 6px rgba(0, 0, 0, 0.35);
	}

	.ch {
		font-family: var(--font-display);
		font-weight: 800;
		font-size: calc(var(--size) * 0.46);
		line-height: 1;
	}

	.empty {
		background: transparent;
		box-shadow: none;
		border: 2px dashed var(--border-strong);
	}

	.dot {
		position: absolute;
		right: -1px;
		bottom: -1px;
		width: calc(var(--size) * 0.3);
		height: calc(var(--size) * 0.3);
		border-radius: 50%;
		background: var(--good);
		border: 2px solid var(--panel);
	}

	.dot.off {
		background: var(--warn);
	}
</style>
