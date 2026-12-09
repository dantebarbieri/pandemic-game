<script lang="ts">
	import { ROLE_INFO } from '#lib/game/info.ts';
	import type { Role } from '#lib/play/types.ts';
	import Icon from './Icon.svelte';

	interface Props {
		role: Role;
		size?: number;
		/** Small seat number on the corner, 1-based. */
		seat?: number;
		/** Announce the role name (otherwise the badge is decorative). */
		labelled?: boolean;
	}

	let { role, size = 36, seat, labelled = false }: Props = $props();
	const info = $derived(ROLE_INFO[role]);
</script>

<span
	class="badge"
	style="--s:{size}px;--fill:{info.fill};--ink:{info.text}"
	role={labelled ? 'img' : undefined}
	aria-label={labelled ? info.name : undefined}
	aria-hidden={labelled ? undefined : 'true'}
>
	<Icon name={info.glyph} size={Math.round(size * 0.58)} stroke={2.1} />
	{#if seat !== undefined}<span class="seat">{seat}</span>{/if}
</span>

<style>
	.badge {
		position: relative;
		display: inline-grid;
		place-items: center;
		flex: none;
		width: var(--s);
		height: var(--s);
		border-radius: 50%;
		color: var(--ink);
		background:
			radial-gradient(circle at 32% 24%, rgba(255, 255, 255, 0.55), transparent 55%),
			linear-gradient(160deg, color-mix(in srgb, white 18%, var(--fill)), var(--fill) 55%, color-mix(in srgb, black 22%, var(--fill)));
		box-shadow:
			inset 0 0 0 1.5px rgba(255, 255, 255, 0.45),
			inset 0 -3px 5px rgba(0, 0, 0, 0.18),
			0 0 0 1.5px rgba(0, 0, 0, 0.35),
			0 3px 8px -2px rgba(0, 0, 0, 0.5);
	}

	.seat {
		position: absolute;
		right: -3px;
		bottom: -3px;
		min-width: 1.05rem;
		height: 1.05rem;
		padding: 0 0.2rem;
		display: grid;
		place-items: center;
		border-radius: 999px;
		background: var(--panel);
		color: var(--fg);
		border: 1px solid var(--border-strong);
		font-size: 0.66rem;
		font-weight: 800;
		line-height: 1;
	}
</style>
