<script lang="ts">
	import type { Snippet } from 'svelte';
	import { onMount } from 'svelte';

	interface Props {
		title: string;
		onclose?: () => void;
		/** When false the dialog cannot be dismissed with Escape or the close button. */
		dismissible?: boolean;
		children: Snippet;
		actions?: Snippet;
	}

	let { title, onclose, dismissible = true, children, actions }: Props = $props();

	let dlg = $state<HTMLDialogElement>();
	const titleId = `dlg-${Math.random().toString(36).slice(2, 9)}`;

	onMount(() => {
		const el = dlg;
		const previous = document.activeElement instanceof HTMLElement ? document.activeElement : null;
		el?.showModal();
		return () => {
			if (el?.open) el.close();
			previous?.focus?.();
		};
	});

	function onCancel(e: Event) {
		e.preventDefault();
		if (dismissible) onclose?.();
	}
</script>

<dialog bind:this={dlg} class="modal" aria-labelledby={titleId} oncancel={onCancel}>
	<div class="box">
		<header>
			<h2 id={titleId}>{title}</h2>
			{#if dismissible && onclose}
				<button type="button" class="x" aria-label="Close dialog" onclick={onclose}>×</button>
			{/if}
		</header>
		<div class="body">{@render children()}</div>
		{#if actions}
			<footer>{@render actions()}</footer>
		{/if}
	</div>
</dialog>

<style>
	.box {
		display: flex;
		flex-direction: column;
		max-height: calc(100dvh - 1.5rem);
	}

	header {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 1rem;
		padding: 0.8rem 1rem 0.4rem;
	}

	h2 {
		margin: 0;
		font-size: 1.15rem;
	}

	.x {
		background: transparent;
		border: 0;
		font-size: 1.6rem;
		line-height: 1;
		cursor: pointer;
		color: var(--muted);
		padding: 0 0.3rem;
	}

	.body {
		padding: 0.3rem 1rem 0.8rem;
		overflow: auto;
	}

	footer {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
		justify-content: flex-end;
		padding: 0.7rem 1rem 0.9rem;
		border-top: 1px solid var(--border);
	}
</style>
