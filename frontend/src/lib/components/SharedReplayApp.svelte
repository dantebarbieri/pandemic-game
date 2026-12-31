<script lang="ts">
	// `/shared/{token}`: a finished game someone made public. Needs no account and asks for none.
	import { resolve } from '$app/paths';
	import { onMount } from 'svelte';
	import { hideFromSearch } from '@danteb/accounts-client/replay-share';
	import { DEFAULT_SERVER_URL } from '#lib/play/rest-client.ts';
	import ReplayView from '#lib/replay/ReplayView.svelte';
	import { loadShared, sharedDataUrl, type SharedLoad } from '#lib/replay/bundle.ts';

	let { token }: { token: string } = $props();

	let shared = $state.raw<SharedLoad | { kind: 'loading' }>({ kind: 'loading' });

	onMount(() => {
		void load();
		return hideFromSearch();
	});

	async function load() {
		shared = { kind: 'loading' };
		shared = await loadShared(DEFAULT_SERVER_URL, token);
	}

	const heading = $derived(
		shared.kind === 'stopped'
			? 'This link does not work any more'
			: shared.kind === 'unplayable'
				? 'This replay cannot be played here'
				: 'Shared replay'
	);
</script>

<svelte:head>
	<title>{shared.kind === 'ok' ? `Shared replay by ${shared.by}` : heading} · Pandemic</title>
</svelte:head>

{#snippet data()}
	<a href={sharedDataUrl(DEFAULT_SERVER_URL, token)} rel="nofollow external">this game as data (JSON)</a>
{/snippet}

{#if shared.kind === 'ok'}
	{@const { replay, by } = shared}
	{#snippet intro()}
		<section class="panel about">
			<h1>A game shared by {by}</h1>
			<p>
				Press Play to watch it, or go one step at a time.
				{#if replay.revealed}
					Every hand and both draw piles are open.
				{:else}
					The game ended early, before anyone won or lost. Every hand is open, but the draw piles stay
					hidden.
				{/if}
				Names of other people are hidden.
			</p>
			<p class="muted small">For programs: {@render data()}.</p>
		</section>
	{/snippet}
	<ReplayView given={replay} {intro} />
{:else}
	<section class="panel message">
		<h1>{heading}</h1>
		{#if shared.kind === 'loading'}
			<p role="status">Loading the replay…</p>
		{:else if shared.kind === 'stopped'}
			<p role="alert">
				The person who shared this replay may have stopped sharing it, or part of the link is missing. Ask
				them for a new link.
			</p>
		{:else if shared.kind === 'unplayable'}
			<p role="alert">
				This replay was recorded by another version of the game. The link itself is fine.
				{#if shared.data}You can still open {@render data()}.{/if}
			</p>
		{:else}
			<p role="alert">{shared.message}</p>
		{/if}
		{#if shared.kind !== 'loading'}
			<div class="row">
				{#if shared.kind === 'error'}
					<button type="button" class="btn primary" onclick={load}>Try again</button>
				{/if}
				<a class="btn" href={resolve('/')}>See the game</a>
			</div>
		{/if}
	</section>
{/if}

<style>
	.about,
	.message {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: 0.5rem;
		border-radius: var(--radius);
	}

	.about {
		padding: 0.8rem 1rem;
		margin-bottom: 0.6rem;
	}

	.message {
		max-width: 34rem;
		margin: 1rem auto;
		padding: 1.4rem;
		gap: 0.8rem;
	}

	h1,
	p {
		margin: 0;
	}

	h1 {
		overflow-wrap: anywhere;
	}

	.about h1 {
		font-size: var(--text-xl);
	}

	.small {
		font-size: 0.88rem;
	}

	.row {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
	}
</style>
