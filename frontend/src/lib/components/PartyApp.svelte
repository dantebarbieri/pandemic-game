<script lang="ts">
	import { resolve } from '$app/paths';
	import { onDestroy, onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import { ALL_GAMES_URL } from '#lib/paths.ts';
	import { accounts } from '#lib/play/accounts.svelte.ts';
	import {
		heldPartySeat,
		joinParty,
		nameFromHash,
		partyErrorText,
		watchableRoom,
		watchParty
	} from '#lib/play/party.ts';
	import {
		cleanName,
		loadPlayerName,
		MAX_NAME_LENGTH,
		partySeats,
		savePlayerName,
		saveSession,
		SignInNeeded,
		type OnlineSession
	} from '#lib/play/session.ts';
	import Icon from '#lib/components/ui/Icon.svelte';

	let { party }: { party: string } = $props();

	/** How long the account connection may hold up joining. */
	const ACCOUNT_WAIT_MS = 2000;

	let name = $state('');
	let busy = $state(true);
	let error = $state<string | null>(null);
	/** Room that has no seat left but can be watched. */
	let watchCode = $state<string | null>(null);
	/** A seat here is kept for an account that is not signed in. */
	let kept = $state(false);
	let left = false;

	onMount(() => void open());
	onDestroy(() => (left = true));

	/** Another account's seat, or one the player chose to go without, is kept but not used. */
	async function holds(code: string, account: string): Promise<boolean | null> {
		if (kept) return null;
		try {
			return await accounts.holds(code, account);
		} catch (e) {
			if (e instanceof SignInNeeded && accounts.account) return null;
			throw e;
		}
	}

	async function open(watch: string | null = null) {
		busy = true;
		error = null;
		watchCode = null;
		try {
			const last = partySeats(party)[0];
			if (last && !name) name = last.name;
			const held = await heldPartySeat(party, holds);
			if (held) {
				enter(held);
				return;
			}
			// Lost before it ever connected: joining again by itself could go round in circles.
			if (last?.unconfirmed) throw new Error('The room did not keep your seat. Try again.');
			const { account, token } = await accounts.identify(ACCOUNT_WAIT_MS);
			if (left) return;
			// A guest account's name is a placeholder, so it does not beat a name someone chose.
			const accountName = account?.kind === 'full' ? account.name : '';
			name =
				cleanName(name) || cleanName(accountName) || nameFromHash(window.location.hash) || cleanName(loadPlayerName());
			if (!name) {
				busy = false;
				return;
			}
			const session = watch
				? await watchParty(party, watch, name, token, account?.id)
				: await joinParty(party, name, token, account?.id);
			savePlayerName(name);
			enter(session);
		} catch (e) {
			kept = e instanceof SignInNeeded;
			watchCode = await watchableRoom(e);
			error = partyErrorText(e);
			busy = false;
		}
	}

	/** Hand the seat to the room page, which connects to this tab's stored session. */
	function enter(session: OnlineSession) {
		saveSession(session);
		if (!left) void goto(resolve(`play/${session.code}`), { replace: true });
	}
</script>

<svelte:head>
	<title>Join the game · Pandemic</title>
</svelte:head>

{#if busy}
	<p class="muted wait" role="status"><Icon name="hourglass" size={18} /> Joining the game…</p>
{:else}
	<section class="panel" aria-labelledby="party-title">
		<h1 id="party-title">{error ? 'Could not join the game' : 'Join the game'}</h1>
		{#if error}<p class="bad" role="alert">{error}</p>{/if}
		{#if watchCode}<p>You can still watch.</p>{/if}
		<form
			onsubmit={(e) => {
				e.preventDefault();
				void open();
			}}
		>
			<label class="field">
				Your name
				<input
					type="text"
					name="player-name"
					autocomplete="nickname"
					required
					maxlength={MAX_NAME_LENGTH}
					bind:value={name}
				/>
			</label>
			<div class="row">
				<button type="submit" class="btn primary">{kept ? 'Join with this name instead' : error ? 'Try again' : 'Join'}</button>
				{#if kept && accounts.client}<a class="btn" href={accounts.client.loginUrl()}>Sign in</a>{/if}
				{#if watchCode}
					<button type="button" class="btn" onclick={() => open(watchCode)}><Icon name="eye" size={16} /> Watch</button>
				{/if}
				{#if error}<a class="btn" href={ALL_GAMES_URL}>All games</a>{/if}
			</div>
		</form>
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

	form {
		display: grid;
		gap: 0.7rem;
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
