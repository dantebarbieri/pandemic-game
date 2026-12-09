<script lang="ts">
	import { describeAction } from '#lib/game/describe.ts';
	import type { LogContext } from '#lib/game/log.ts';
	import { seatName } from '#lib/play/seating.ts';
	import type { PendingRequest } from '#lib/play/types.ts';
	import Modal from './Modal.svelte';

	interface Props {
		pending: PendingRequest;
		ctx: LogContext;
		names: readonly string[];
		onapprove: () => void;
		ondecline: () => void;
	}

	let { pending, ctx, names, onapprove, ondecline }: Props = $props();
</script>

<Modal title="Approval needed" dismissible={false}>
	<p>
		<strong>{seatName(names, pending.requester)}</strong> would like to
		{describeAction(pending.action, ctx)}.
	</p>
	<p class="muted">Declining costs nothing; the request is simply dropped.</p>
	{#snippet actions()}
		<button type="button" class="btn danger" onclick={ondecline}>Decline</button>
		<button type="button" class="btn primary" onclick={onapprove}>Approve</button>
	{/snippet}
</Modal>
