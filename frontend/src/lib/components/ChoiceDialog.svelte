<script module lang="ts">
	import type { PlayerAction } from '#lib/play/types.ts';

	export interface Choice {
		label: string;
		detail?: string;
		action: PlayerAction;
	}
</script>

<script lang="ts">
	import type { IconName } from '#lib/art/icons.ts';
	import Modal from './Modal.svelte';
	import Icon from './ui/Icon.svelte';

	interface Props {
		title: string;
		intro?: string;
		choices: readonly Choice[];
		icon?: IconName;
		onpick: (action: PlayerAction) => void;
		onclose: () => void;
	}

	let { title, intro, choices, icon = 'move', onpick, onclose }: Props = $props();

	const uid = $props.id();
</script>

<Modal {title} {onclose} size="sm">
	{#snippet lead()}
		<span class="lead-ic"><Icon name={icon} size={20} /></span>
	{/snippet}
	{#if intro}<p class="intro muted">{intro}</p>{/if}
	<ul>
		{#each choices as choice, i (i)}
			<li>
				<button
					type="button"
					class="choice"
					aria-label={choice.label}
					aria-describedby={choice.detail ? `${uid}-${i}` : undefined}
					onclick={() => onpick(choice.action)}
				>
					<span class="tx">
						<span class="lb">{choice.label}</span>
						{#if choice.detail}<span class="dt" id="{uid}-{i}">{choice.detail}</span>{/if}
					</span>
					<span class="go" aria-hidden="true"><Icon name="move" size={16} /></span>
				</button>
			</li>
		{/each}
	</ul>
	{#snippet actions()}
		<button type="button" class="btn ghost" onclick={onclose}>Cancel</button>
	{/snippet}
</Modal>

<style>
	.lead-ic {
		display: inline-grid;
		place-items: center;
		width: 2.3rem;
		height: 2.3rem;
		border-radius: 50%;
		background: color-mix(in srgb, var(--accent) 22%, var(--bg-elev));
		color: var(--accent-text);
		box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--accent) 35%, transparent);
	}

	.intro {
		margin: 0 0 0.8rem;
	}

	ul {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.5rem;
	}

	.choice {
		display: flex;
		align-items: center;
		gap: 0.8rem;
		width: 100%;
		padding: 0.7rem 0.9rem;
		border-radius: var(--radius-sm);
		border: 1px solid var(--border-strong);
		background: linear-gradient(180deg, color-mix(in srgb, white 5%, var(--panel-2)), var(--panel-2));
		color: var(--fg-strong);
		font: inherit;
		text-align: left;
		cursor: pointer;
		transition:
			transform 0.14s var(--ease),
			border-color 0.14s var(--ease),
			box-shadow 0.14s var(--ease);
	}

	.choice:hover {
		transform: translateY(-1px);
		border-color: var(--accent);
		box-shadow: var(--shadow-sm);
	}

	.choice:active {
		transform: none;
	}

	.tx {
		display: grid;
		gap: 0.1rem;
		flex: 1;
		min-width: 0;
	}

	.lb {
		font-weight: 700;
	}

	.dt {
		font-size: 0.85rem;
		color: var(--muted);
	}

	.go {
		flex: none;
		color: var(--accent-text);
		transition: transform 0.14s var(--ease);
	}

	.choice:hover .go {
		transform: translateX(3px);
	}
</style>
