<script lang="ts">
	import type { Snippet } from 'svelte';
	import type { IconName } from '#lib/art/icons.ts';
	import Icon from './Icon.svelte';

	interface Props {
		label: string;
		icon?: IconName;
		/** Replaces the icon (for example a disease marker). */
		lead?: Snippet;
		variant?: 'default' | 'primary' | 'event' | 'danger';
		/** Small count shown after the label. */
		badge?: string | number | null;
		/** When set, the button is unavailable and this says why. It stays focusable. */
		reason?: string | null;
		/** Accessible name when it should differ from the visible label. */
		name?: string;
		/** Extra accent line on the left edge (disease colors). */
		edge?: string;
		/** Text read before the visible label, for screen readers only. */
		srPrefix?: string;
		title?: string;
		onclick?: () => void;
		onblocked?: (reason: string) => void;
	}

	let {
		label,
		icon,
		lead,
		variant = 'default',
		badge = null,
		reason = null,
		name,
		edge,
		srPrefix,
		title,
		onclick,
		onblocked
	}: Props = $props();

	const uid = $props.id();

	function click() {
		if (reason) onblocked?.(reason);
		else onclick?.();
	}
</script>

<button
	type="button"
	class="act {variant}"
	class:blocked={!!reason}
	aria-disabled={reason ? 'true' : undefined}
	aria-describedby={reason ? `why-${uid}` : undefined}
	aria-label={name}
	data-tip={reason ?? undefined}
	title={reason ? undefined : title}
	style:--edge={edge}
	onclick={click}
>
	{#if srPrefix}<span class="sr-only">{srPrefix}</span>{/if}
	<span class="ic" aria-hidden="true">
		{#if lead}{@render lead()}{:else if icon}<Icon name={icon} size={18} />{/if}
	</span>
	<span class="lb">{label}</span>
	{#if badge !== null && badge !== ''}<span class="bd" aria-hidden="true">{badge}</span>{/if}
	{#if reason}<span id="why-{uid}" class="sr-only">Unavailable: {reason}</span>{/if}
</button>

<style>
	.act {
		position: relative;
		display: inline-flex;
		align-items: center;
		gap: 0.55rem;
		min-height: 2.85rem;
		padding: 0.3rem 0.95rem 0.3rem 0.4rem;
		border-radius: 999px;
		border: 1px solid var(--border-strong);
		background: linear-gradient(180deg, color-mix(in srgb, white 6%, var(--panel-2)), var(--panel-2));
		color: var(--fg-strong);
		font: inherit;
		font-size: 0.95rem;
		font-weight: 750;
		cursor: pointer;
		box-shadow:
			inset 0 1px 0 var(--hairline-hi),
			var(--shadow-sm);
		transition:
			transform 0.14s var(--ease),
			border-color 0.14s var(--ease),
			background 0.14s var(--ease),
			box-shadow 0.14s var(--ease);
	}

	.act:hover:not(.blocked) {
		transform: translateY(-2px);
		border-color: var(--accent);
		box-shadow:
			inset 0 1px 0 var(--hairline-hi),
			var(--shadow-md);
	}

	.act:active:not(.blocked) {
		transform: translateY(0);
		box-shadow: inset 0 1px 3px rgba(0, 0, 0, 0.3);
	}

	.ic {
		display: inline-grid;
		place-items: center;
		flex: none;
		width: 2.1rem;
		height: 2.1rem;
		border-radius: 50%;
		background: color-mix(in srgb, var(--accent) 22%, var(--bg-elev));
		color: var(--accent-text);
		box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--accent) 35%, transparent);
	}

	.lb {
		line-height: 1.1;
	}

	.bd {
		display: inline-grid;
		place-items: center;
		min-width: 1.35rem;
		height: 1.35rem;
		padding: 0 0.3rem;
		border-radius: 999px;
		background: var(--bg-deep);
		color: var(--fg-strong);
		font-size: 0.78rem;
		font-weight: 800;
	}

	.act[style*='--edge'] {
		border-color: var(--edge);
		box-shadow:
			inset 0 1px 0 var(--hairline-hi),
			inset 0 0 0 1px color-mix(in srgb, var(--edge) 55%, transparent),
			var(--shadow-sm);
	}

	.act[style*='--edge'] .ic {
		background: color-mix(in srgb, var(--edge) 28%, var(--bg-elev));
		box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--edge) 55%, transparent);
	}

	.primary {
		background: linear-gradient(180deg, var(--accent-hi), var(--accent));
		border-color: var(--accent-hi);
		color: var(--accent-ink);
		box-shadow:
			inset 0 1px 0 rgba(255, 255, 255, 0.5),
			0 4px 14px -4px color-mix(in srgb, var(--accent) 60%, transparent);
	}

	.primary .ic {
		background: rgba(0, 0, 0, 0.14);
		color: var(--accent-ink);
		box-shadow: none;
	}

	.primary .bd {
		background: rgba(0, 0, 0, 0.2);
		color: var(--accent-ink);
	}

	.event {
		border-style: dashed;
		border-color: color-mix(in srgb, var(--accent) 65%, var(--border-strong));
		background: linear-gradient(
			180deg,
			color-mix(in srgb, #5b7be8 18%, var(--panel-2)),
			color-mix(in srgb, #3a53b0 12%, var(--panel-2))
		);
	}

	.danger {
		border-color: color-mix(in srgb, var(--bad) 70%, var(--border));
		background: linear-gradient(180deg, color-mix(in srgb, var(--bad) 20%, var(--panel-2)), var(--panel-2));
	}

	.danger .ic {
		background: color-mix(in srgb, var(--bad) 25%, var(--bg-elev));
		color: var(--bad);
		box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--bad) 45%, transparent);
	}

	.blocked {
		cursor: not-allowed;
		color: var(--muted);
		background: color-mix(in srgb, var(--bg-elev) 70%, transparent);
		border-style: dashed;
		border-color: var(--border);
		box-shadow: none;
	}

	.blocked .ic {
		background: color-mix(in srgb, var(--fg) 6%, transparent);
		color: var(--muted);
		box-shadow: none;
	}

	@media (max-width: 520px) {
		.act {
			min-height: 2.75rem;
			font-size: 0.92rem;
			padding-right: 0.8rem;
		}
	}
</style>
