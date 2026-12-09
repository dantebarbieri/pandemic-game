<script lang="ts">
	interface Props {
		/** Name of the player who should take the device. */
		name: string;
		roleLabel: string;
		reason: string;
		onreveal: () => void;
	}

	let { name, roleLabel, reason, onreveal }: Props = $props();
</script>

<div class="handoff panel" role="alertdialog" aria-labelledby="handoff-title" aria-describedby="handoff-why">
	<p class="eyebrow">Private hand</p>
	<h2 id="handoff-title">Hand the device to {name}</h2>
	<p class="role">{roleLabel}</p>
	<p id="handoff-why" class="muted">{reason}</p>
	<p class="muted small">Everyone else should look away before the button is pressed.</p>
	<!-- svelte-ignore a11y_autofocus -->
	<button type="button" class="btn primary big" autofocus onclick={onreveal}>
		I am {name}, show my hand
	</button>
</div>

<style>
	.handoff {
		max-width: 30rem;
		margin: 3rem auto;
		text-align: center;
		display: grid;
		gap: 0.6rem;
		justify-items: center;
	}

	.handoff p,
	.handoff h2 {
		margin: 0;
	}

	.eyebrow {
		text-transform: uppercase;
		letter-spacing: 0.12em;
		font-size: 0.75rem;
		color: var(--accent);
		font-weight: 700;
	}

	h2 {
		font-size: 1.6rem;
	}

	.role {
		font-weight: 600;
	}

	.small {
		font-size: 0.85rem;
	}
</style>
