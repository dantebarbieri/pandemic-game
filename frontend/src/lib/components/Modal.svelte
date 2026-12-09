<script lang="ts">
	import type { Snippet } from 'svelte';
	import { onMount } from 'svelte';
	import Icon from './ui/Icon.svelte';

	interface Props {
		title: string;
		onclose?: () => void;
		/** When false the dialog cannot be dismissed with Escape or the close button. */
		dismissible?: boolean;
		/** Dialog width: small prompts, regular forms, wide lists. */
		size?: 'sm' | 'md' | 'lg';
		children: Snippet;
		actions?: Snippet;
		/** Optional art shown beside the title. */
		lead?: Snippet;
	}

	let { title, onclose, dismissible = true, size = 'md', children, actions, lead }: Props = $props();

	const widths = { sm: '26rem', md: '36rem', lg: '52rem' } as const;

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

	// A click on the backdrop lands on the dialog element itself rather than on the box inside.
	function onBackdrop(e: MouseEvent) {
		if (dismissible && e.target === dlg) onclose?.();
	}
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
<dialog
	bind:this={dlg}
	class="modal"
	aria-labelledby={titleId}
	oncancel={onCancel}
	onclick={onBackdrop}
	style:max-width={`min(${widths[size]}, calc(100vw - 1.5rem))`}
>
	<div class="box">
		<header>
			{#if lead}<span class="lead">{@render lead()}</span>{/if}
			<h2 id={titleId}>{title}</h2>
			{#if dismissible && onclose}
				<button type="button" class="x" aria-label="Close dialog" onclick={onclose}>
					<Icon name="x" size={18} />
				</button>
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
		gap: 0.7rem;
		padding: 0.95rem 1.1rem 0.7rem;
		border-bottom: 1px solid var(--hairline);
		background: linear-gradient(180deg, color-mix(in srgb, var(--accent) 7%, transparent), transparent);
	}

	.lead {
		display: inline-flex;
		flex: none;
	}

	h2 {
		margin: 0;
		flex: 1;
		font-family: var(--font-display);
		font-size: 1.3rem;
		font-weight: 650;
		letter-spacing: 0.005em;
		line-height: 1.15;
	}

	.x {
		flex: none;
		display: inline-grid;
		place-items: center;
		width: 2.1rem;
		height: 2.1rem;
		border-radius: 999px;
		border: 1px solid transparent;
		background: transparent;
		cursor: pointer;
		color: var(--muted);
		transition:
			background 0.15s var(--ease),
			color 0.15s var(--ease),
			border-color 0.15s var(--ease);
	}

	.x:hover {
		background: var(--panel-2);
		border-color: var(--border);
		color: var(--fg-strong);
	}

	@media (pointer: coarse) {
		.x {
			width: 2.75rem;
			height: 2.75rem;
		}
	}

	.body {
		padding: 0.9rem 1.1rem 1rem;
		overflow: auto;
	}

	footer {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
		justify-content: flex-end;
		padding: 0.75rem 1.1rem 0.95rem;
		border-top: 1px solid var(--hairline);
		background: color-mix(in srgb, var(--bg-deep) 35%, transparent);
	}
</style>
