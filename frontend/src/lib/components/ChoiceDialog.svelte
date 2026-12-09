<script module lang="ts">
	import type { PlayerAction } from '#lib/play/types.ts';

	export interface Choice {
		label: string;
		detail?: string;
		action: PlayerAction;
	}
</script>

<script lang="ts">
	import Modal from './Modal.svelte';

	interface Props {
		title: string;
		intro?: string;
		choices: readonly Choice[];
		onpick: (action: PlayerAction) => void;
		onclose: () => void;
	}

	let { title, intro, choices, onpick, onclose }: Props = $props();
</script>

<Modal {title} {onclose}>
	{#if intro}<p>{intro}</p>{/if}
	<ul>
		{#each choices as choice, i (i)}
			<li>
				<button type="button" class="btn" onclick={() => onpick(choice.action)}>
					{choice.label}
				</button>
				{#if choice.detail}<span class="muted">{choice.detail}</span>{/if}
			</li>
		{/each}
	</ul>
	{#snippet actions()}
		<button type="button" class="btn ghost" onclick={onclose}>Cancel</button>
	{/snippet}
</Modal>

<style>
	ul {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.5rem;
	}

	li {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.3rem 0.8rem;
	}
</style>
