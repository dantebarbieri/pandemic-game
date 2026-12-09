<script lang="ts">
	import { describeAction } from '#lib/game/describe.ts';
	import type { LogContext } from '#lib/game/log.ts';
	import { seatName } from '#lib/play/seating.ts';
	import type { PendingRequest } from '#lib/play/types.ts';
	import Modal from './Modal.svelte';
	import Icon from './ui/Icon.svelte';

	interface Props {
		pending: PendingRequest;
		ctx: LogContext;
		names: readonly string[];
		onapprove: () => void;
		ondecline: () => void;
		/** False when the engine will not accept Approve (the giver does not hold the card). */
		canApprove?: boolean;
	}

	let { pending, ctx, names, onapprove, ondecline, canApprove = true }: Props = $props();
</script>

<Modal title="Approval needed" dismissible={false} size="sm">
	{#snippet lead()}
		<span class="lead-ic"><Icon name="shield" size={20} /></span>
	{/snippet}
	<p class="ask">
		<strong>{seatName(names, pending.requester)}</strong> would like to
		{describeAction(pending.action, ctx)}.
	</p>
	{#if canApprove}
		<p class="muted">Declining costs nothing; the request is simply dropped.</p>
	{:else}
		<p class="warn" role="status" data-testid="approve-unavailable">
			You can’t approve this: you don’t hold that card. Decline to drop the request.
		</p>
	{/if}
	{#snippet actions()}
		<button type="button" class="btn danger" onclick={ondecline}><Icon name="x" size={16} /> Decline</button>
		{#if canApprove}
			<button type="button" class="btn primary" onclick={onapprove}><Icon name="check" size={16} /> Approve</button>
		{/if}
	{/snippet}
</Modal>

<style>
	.warn {
		margin: 0;
		font-weight: 650;
		color: var(--warn);
	}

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

	.ask {
		margin: 0 0 0.6rem;
		font-size: 1.05rem;
		line-height: 1.45;
	}
</style>
