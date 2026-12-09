<script lang="ts">
	import { connectivity } from '#lib/play/connectivity.svelte.ts';
	import Icon from './ui/Icon.svelte';
</script>

<!-- The live region stays in the page so assistive tech announces the change when it fills. -->
<div class="offline-wrap" role="status" data-testid="offline-banner-region">
	{#if !connectivity.online}
		<p class="offline" data-testid="offline-banner">
			<Icon name="warn" size={16} />
			<span>
				<strong>You're offline.</strong>
				<span class="rest">Local games still work. Online rooms need a connection.</span>
			</span>
		</p>
	{/if}
</div>

<style>
	.offline-wrap:empty {
		display: none;
	}

	.offline {
		display: flex;
		align-items: center;
		justify-content: center;
		gap: 0.5rem;
		margin: 0;
		padding: 0.4rem max(0.8rem, env(safe-area-inset-right)) 0.4rem max(0.8rem, env(safe-area-inset-left));
		font-size: 0.86rem;
		line-height: 1.35;
		text-align: center;
		color: var(--fg-strong);
		background: color-mix(in srgb, var(--warn) 22%, var(--bg-elev));
		border-bottom: 1px solid color-mix(in srgb, var(--warn) 55%, var(--border));
	}

	.offline :global(svg) {
		color: var(--warn);
	}
</style>
