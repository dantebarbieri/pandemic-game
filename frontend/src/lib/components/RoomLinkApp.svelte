<script lang="ts">
	import { resolve } from '$app/paths';
	import { onDestroy, onMount, untrack } from 'svelte';
	import { goto } from '$app/navigation';
	import { accounts } from '#lib/play/accounts.svelte.ts';
	import type { MyRoom } from '#lib/play/rest-client.ts';
	import { accountSeat, anonymousSeat, saveSession, type OnlineSession } from '#lib/play/session.ts';
	import Icon from '#lib/components/ui/Icon.svelte';

	let { code }: { code: string } = $props();

	let view = $state<'checking' | 'signin' | 'choose' | 'failed'>('checking');
	/** The seat the signed-in account holds in this room. */
	let mine = $state.raw<OnlineSession | null>(null);
	/** Another seat this browser keeps for the room, taken with just a name. */
	let other = $state.raw<OnlineSession | null>(null);
	let started = $state(false);
	let left = false;
	let attempt = 0;

	const accountId = $derived(accounts.account?.id);
	const status = $derived(accounts.state?.status);

	onMount(() => void accounts.init().then(() => (started = true)));
	onDestroy(() => (left = true));

	$effect(() => {
		if (!started) return;
		if (!accounts.client) toRoom();
		// Looked at again when accounts recovers, unless there is a choice to make.
		else if (accountId && status) untrack(() => view !== 'choose' && void open());
		else if (status === 'ready') view = 'signin';
		else view = status === 'unavailable' ? 'failed' : 'checking';
	});

	async function open() {
		const account = accounts.account;
		if (!account) return void accounts.client?.start();
		const current = ++attempt;
		view = 'checking';
		let room: MyRoom | undefined;
		try {
			room = await accounts.seatIn(code, account.id);
		} catch {
			if (current === attempt) view = 'failed';
			return;
		}
		if (current !== attempt || accounts.account?.id !== account.id) return;
		if (!room) return toRoom();
		mine = accountSeat(room, account);
		other = anonymousSeat(code);
		if (other) view = 'choose';
		else enter(mine);
	}

	/** Hand the seat to the room page, which connects to this tab's stored session. */
	function enter(session: OnlineSession) {
		if (left) return;
		saveSession(session);
		toRoom();
	}

	function toRoom() {
		if (!left) void goto(resolve(`play/${encodeURIComponent(code)}`), { replace: true });
	}
</script>

<svelte:head>
	<title>Room {code} · Pandemic</title>
</svelte:head>

{#if view === 'checking'}
	<p class="muted wait" role="status"><Icon name="hourglass" size={18} /> Opening room {code}…</p>
{:else}
	<section class="panel" aria-labelledby="room-link-title" data-testid="room-link">
		<h1 id="room-link-title">Room {code}</h1>
		{#if view === 'choose' && mine && other}
			<p>
				You have two seats in this room: one with your account, and one as {other.name} that only this browser
				keeps. If you use your account's seat, this browser forgets the other one.
			</p>
			<div class="row">
				<button type="button" class="btn primary" onclick={() => mine && enter(mine)}>Use my account's seat</button>
				<button type="button" class="btn" onclick={() => other && enter(other)}>Continue as {other.name}</button>
			</div>
		{:else}
			{#if view === 'signin'}
				<p>Sign in to get back to your seat.</p>
			{:else}
				<p class="bad" role="alert">Your seat could not be looked up. Try again in a moment.</p>
			{/if}
			<div class="row">
				{#if view === 'signin'}
					<a class="btn primary" href={accounts.client?.loginUrl()}>Sign in</a>
				{:else}
					<button type="button" class="btn primary" onclick={open}>Try again</button>
				{/if}
				<a class="btn" href={resolve(`play/${encodeURIComponent(code)}`)}>Open without signing in</a>
			</div>
		{/if}
	</section>
{/if}

<style>
	section {
		max-width: 34rem;
		margin: 1rem auto;
		padding: 1.5rem 1.4rem 1.6rem;
	}

	h1 {
		font-size: 1.6rem;
		margin: 0 0 0.6rem;
	}

	p {
		margin: 0 0 0.6rem;
	}

	.row {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
	}

	.row .btn {
		flex: 1 1 9rem;
	}

	.bad {
		color: var(--bad);
	}

	.wait {
		display: flex;
		align-items: center;
		justify-content: center;
		gap: 0.5rem;
		margin: 2rem 0;
	}
</style>
