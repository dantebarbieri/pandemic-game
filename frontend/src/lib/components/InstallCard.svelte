<script lang="ts">
	import { asset } from '$app/paths';
	import { installPrompt } from '#lib/pwa/install.svelte.ts';
	import Icon from './ui/Icon.svelte';
</script>

{#if installPrompt.visible}
	<aside class="install panel" aria-label="Install the app" data-testid="install-card">
		<img src={asset('icons/icon-192.png')} alt="" width="48" height="48" />
		<div class="tx">
			<strong>Install Pandemic</strong>
			{#if installPrompt.available}
				<p>Add it to your home screen: it opens like an app and local games work offline.</p>
			{:else}
				<p>
					To install, tap <Icon name="share" size={14} /> <strong>Share</strong>, then
					<strong>Add to Home Screen</strong>. Local games then work offline.
				</p>
			{/if}
		</div>
		<div class="btns">
			{#if installPrompt.available}
				<button type="button" class="btn primary" onclick={() => installPrompt.install()}>Install</button>
			{/if}
			<button type="button" class="btn ghost" onclick={() => installPrompt.dismiss()}>Not now</button>
		</div>
	</aside>
{/if}

<style>
	.install {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.7rem 0.9rem;
		max-width: 34rem;
		margin: 1rem auto 0;
		text-align: left;
	}

	img {
		border-radius: 11px;
		flex: none;
	}

	.tx {
		flex: 1 1 14rem;
		min-width: 0;
	}

	.tx p {
		margin: 0.1rem 0 0;
		font-size: 0.9rem;
		color: var(--muted);
		line-height: 1.4;
	}

	.tx :global(svg) {
		vertical-align: -2px;
	}

	.btns {
		display: inline-flex;
		gap: 0.4rem;
	}
</style>
