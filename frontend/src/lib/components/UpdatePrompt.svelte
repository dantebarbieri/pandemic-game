<script lang="ts">
	import { pwaUpdate } from '#lib/pwa/update.svelte.ts';
	import Icon from './ui/Icon.svelte';
</script>

<div class="region" role="status" data-testid="update-region">
	{#if pwaUpdate.waiting}
		<div class="update" data-testid="update-prompt">
			<span class="ic" aria-hidden="true"><Icon name="info" size={17} /></span>
			<span class="tx">
				<strong>Update available.</strong>
				A new version is ready. Reloading keeps a local game in progress.
			</span>
			<span class="btns">
				<button type="button" class="btn small primary" onclick={() => pwaUpdate.apply()}>Reload</button>
				<button type="button" class="btn small ghost" onclick={() => pwaUpdate.dismiss()}>Later</button>
			</span>
		</div>
	{/if}
</div>

<style>
	.region {
		position: fixed;
		left: max(0.8rem, env(safe-area-inset-left));
		bottom: max(0.8rem, env(safe-area-inset-bottom));
		z-index: 190;
		max-width: min(30rem, calc(100vw - 1.6rem));
		pointer-events: none;
	}

	.update {
		pointer-events: auto;
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.5rem 0.7rem;
		padding: 0.65rem 0.8rem;
		border-radius: var(--radius);
		border: 1px solid var(--border-strong);
		border-left: 4px solid var(--accent);
		background: linear-gradient(180deg, color-mix(in srgb, white 5%, var(--panel)), var(--panel));
		box-shadow: var(--shadow-lg);
		font-size: 0.92rem;
		line-height: 1.4;
	}

	.ic {
		color: var(--accent-text);
		display: inline-grid;
	}

	.tx {
		flex: 1 1 14rem;
		min-width: 0;
	}

	.btns {
		display: inline-flex;
		gap: 0.4rem;
	}

	@media (pointer: coarse) {
		.update :global(.btn.small) {
			min-height: 2.75rem;
			padding-inline: 1rem;
		}
	}
</style>
