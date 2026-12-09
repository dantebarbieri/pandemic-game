<script lang="ts">
	import { toasts } from '#lib/play/toasts.svelte.ts';
	import Icon from './ui/Icon.svelte';
</script>

<div class="toasts" aria-live="polite" aria-atomic="false">
	{#each toasts.items as t (t.id)}
		<div class="toast {t.kind}" role={t.kind === 'error' ? 'alert' : 'status'}>
			<span class="ic" aria-hidden="true">
				<Icon name={t.kind === 'error' ? 'warn' : t.kind === 'success' ? 'check' : 'info'} size={17} />
			</span>
			<span class="tx">{t.text}</span>
			<button type="button" aria-label="Dismiss message" onclick={() => toasts.dismiss(t.id)}>
				<Icon name="x" size={14} />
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
		--tone: var(--link);
		pointer-events: auto;
		display: flex;
		align-items: flex-start;
		gap: 0.6rem;
		padding: 0.65rem 0.7rem 0.65rem 0.8rem;
		border-radius: var(--radius);
		border: 1px solid var(--border-strong);
		border-left: 4px solid var(--tone);
		background: linear-gradient(180deg, color-mix(in srgb, white 5%, var(--panel)), var(--panel));
		box-shadow: var(--shadow-lg);
		font-size: 0.92rem;
		line-height: 1.4;
		animation: pop-in 0.28s var(--ease-spring) both;
	}

	.toast.error {
		--tone: var(--bad);
	}

	.toast.success {
		--tone: var(--good);
	}

	.ic {
		flex: none;
		display: inline-grid;
		place-items: center;
		margin-top: 0.05rem;
		color: var(--tone);
	}

	.tx {
		flex: 1;
		min-width: 0;
	}

	.toast button {
		flex: none;
		display: inline-grid;
		place-items: center;
		width: 1.6rem;
		height: 1.6rem;
		background: transparent;
		border: 0;
		border-radius: 50%;
		cursor: pointer;
		color: var(--muted);
		transition:
			background 0.14s var(--ease),
			color 0.14s var(--ease);
	}

	.toast button:hover {
		background: var(--hairline);
		color: var(--fg-strong);
	}
</style>
