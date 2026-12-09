<script lang="ts">
	import type { Role } from '#lib/play/types.ts';
	import RoleBadge from './ui/RoleBadge.svelte';
	import Icon from './ui/Icon.svelte';

	interface Props {
		/** Name of the player who should take the device. */
		name: string;
		roleLabel: string;
		reason: string;
		onreveal: () => void;
		/** Role emblem shown above the name. */
		role?: Role;
		seat?: number;
	}

	let { name, roleLabel, reason, onreveal, role, seat }: Props = $props();
</script>

<div class="handoff panel" role="alertdialog" aria-labelledby="handoff-title" aria-describedby="handoff-why">
	<div class="emblem" aria-hidden="true">
		<span class="ring"></span>
		{#if role}
			<RoleBadge {role} size={64} seat={seat !== undefined ? seat + 1 : undefined} />
		{:else}
			<Icon name="eye" size={34} />
		{/if}
	</div>
	<p class="eyebrow">Private hand</p>
	<h2 id="handoff-title">Hand the device to {name}</h2>
	<p class="role">{roleLabel}</p>
	<p id="handoff-why" class="muted why">{reason}</p>
	<p class="muted small"><Icon name="eye" size={14} /> Everyone else should look away before the button is pressed.</p>
	<!-- svelte-ignore a11y_autofocus -->
	<button type="button" class="btn primary big" autofocus onclick={onreveal}>
		I am {name}, show my hand
	</button>
</div>

<style>
	.handoff {
		max-width: 30rem;
		margin: 3rem auto;
		padding: 2rem 1.5rem 1.8rem;
		text-align: center;
		display: grid;
		gap: 0.55rem;
		justify-items: center;
		border-radius: var(--radius-lg);
		background:
			radial-gradient(90% 60% at 50% 0%, color-mix(in srgb, var(--accent) 12%, transparent), transparent 70%),
			var(--panel);
	}

	.handoff p,
	.handoff h2 {
		margin: 0;
	}

	.emblem {
		position: relative;
		display: grid;
		place-items: center;
		width: 5.4rem;
		height: 5.4rem;
		margin-bottom: 0.4rem;
		color: var(--accent-text);
	}

	.ring {
		position: absolute;
		inset: 0;
		border-radius: 50%;
		border: 1px solid color-mix(in srgb, var(--accent) 50%, transparent);
		box-shadow: 0 0 30px -6px color-mix(in srgb, var(--accent) 50%, transparent);
		animation: pulse-ring 2.4s ease-out infinite;
	}

	.eyebrow {
		text-transform: uppercase;
		letter-spacing: 0.18em;
		font-size: 0.74rem;
		color: var(--accent-text);
		font-weight: 800;
	}

	.handoff > h2 {
		display: block;
		font-family: var(--font-display);
		font-size: clamp(1.5rem, 6vw, 2rem);
		font-weight: 700;
		line-height: 1.15;
		letter-spacing: 0;
		text-transform: none;
		color: var(--fg-strong);
		margin: 0;
	}

	.handoff > h2::before {
		content: none;
	}

	.role {
		font-family: var(--font-display);
		font-size: 1.1rem;
		font-weight: 600;
		color: var(--fg-strong);
	}

	.why {
		max-width: 24rem;
	}

	.small {
		display: block;
		font-size: 0.85rem;
	}

	.small :global(svg) {
		vertical-align: -0.2em;
		margin-right: 0.3rem;
	}

	.btn {
		margin-top: 0.7rem;
		max-width: 100%;
		white-space: normal;
	}
</style>
