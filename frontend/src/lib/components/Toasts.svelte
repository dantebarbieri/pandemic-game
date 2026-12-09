<script lang="ts">
	import { toasts } from '#lib/play/toasts.svelte.ts';
</script>

<div class="toasts" aria-live="polite" aria-atomic="false">
	{#each toasts.items as t (t.id)}
		<div class="toast {t.kind}" role={t.kind === 'error' ? 'alert' : 'status'}>
			<span>{t.text}</span>
			<button type="button" aria-label="Dismiss message" onclick={() => toasts.dismiss(t.id)}>
				×
			</button>
		</div>
	{/each}
</div>

<style>
	.toasts {
		position: fixed;
		right: 0.8rem;
		bottom: 0.8rem;
		z-index: 200;
		display: flex;
		flex-direction: column;
		gap: 0.5rem;
		max-width: min(26rem, calc(100vw - 1.6rem));
		pointer-events: none;
	}

	.toast {
		pointer-events: auto;
		display: flex;
		align-items: flex-start;
		gap: 0.6rem;
		padding: 0.6rem 0.8rem;
		border-radius: 10px;
		border: 1px solid var(--border);
		border-left-width: 5px;
		background: var(--panel);
		box-shadow: var(--shadow);
		font-size: 0.92rem;
	}

	.toast.error {
		border-left-color: var(--bad);
	}

	.toast.info {
		border-left-color: var(--link);
	}

	.toast.success {
		border-left-color: var(--good);
	}

	.toast span {
		flex: 1;
	}

	.toast button {
		background: transparent;
		border: 0;
		font-size: 1.2rem;
		line-height: 1;
		cursor: pointer;
		color: var(--muted);
		padding: 0 0.2rem;
	}
</style>
