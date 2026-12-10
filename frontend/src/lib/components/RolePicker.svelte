<script lang="ts">
	import { ROLE_INFO } from '#lib/game/info.ts';
	import { toggleRole } from '#lib/game/role-choice.ts';
	import { ROLES, type Role } from '#lib/play/types.ts';
	import RoleBadge from './ui/RoleBadge.svelte';

	interface Props {
		selected: readonly Role[];
		onchange: (roles: Role[]) => void;
		/** Accessible name for the group, e.g. "Roles Ann would accept". */
		label: string;
		disabled?: boolean;
	}

	let { selected, onchange, label, disabled = false }: Props = $props();
</script>

<div class="picker" role="group" aria-label={label} data-testid="role-picker">
	{#each ROLES as r (r)}
		{@const on = selected.includes(r)}
		<button
			type="button"
			class="role"
			class:on
			aria-pressed={on}
			title={ROLE_INFO[r].tagline}
			{disabled}
			onclick={() => onchange(toggleRole(selected, r))}
		>
			<RoleBadge role={r} size={22} />
			<span>{ROLE_INFO[r].name}</span>
		</button>
	{/each}
</div>
<p class="hint">{selected.length === 0 ? 'Nothing marked: any role is fine.' : `${selected.length} marked.`}</p>

<style>
	.picker {
		display: flex;
		flex-wrap: wrap;
		gap: 0.35rem;
	}

	.role {
		display: inline-flex;
		align-items: center;
		gap: 0.35rem;
		padding: 0.2rem 0.6rem 0.2rem 0.25rem;
		border-radius: 999px;
		border: 1px solid var(--border-strong);
		background: var(--panel-2);
		color: var(--muted);
		font-size: 0.8rem;
		font-weight: 650;
		cursor: pointer;
		opacity: 0.75;
		transition:
			border-color 0.14s var(--ease),
			opacity 0.14s var(--ease),
			background 0.14s var(--ease);
	}

	.role:hover:not(:disabled) {
		border-color: var(--accent);
		opacity: 1;
	}

	.role.on {
		opacity: 1;
		color: var(--fg-strong);
		border-color: var(--accent);
		background: color-mix(in srgb, var(--accent) 16%, var(--panel-2));
		box-shadow: inset 0 0 0 1px var(--accent);
	}

	.role:disabled {
		cursor: not-allowed;
	}

	.hint {
		margin: 0.35rem 0 0;
		font-size: 0.78rem;
		color: var(--muted);
	}
</style>
