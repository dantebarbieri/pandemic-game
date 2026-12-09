<script lang="ts">
	import { untrack } from 'svelte';
	import { defaultSeatName } from '#lib/play/seating.ts';
	import { MAX_NAME_LENGTH, type LocalSetup } from '#lib/play/session.ts';
	import { DIFFICULTIES, type Difficulty } from '#lib/play/types.ts';

	interface Props {
		initial: LocalSetup;
		onstart: (setup: LocalSetup) => void;
	}

	let { initial, onstart }: Props = $props();

	let players = $state(untrack(() => initial.players));
	let difficulty = $state<Difficulty>(untrack(() => initial.difficulty));
	let hands = $state<'default' | 'open' | 'private'>(
		untrack(() => (initial.openHands === null ? 'default' : initial.openHands ? 'open' : 'private'))
	);
	let names = $state<string[]>(untrack(() => Array.from({ length: 6 }, (_, i) => initial.names[i] ?? '')));

	const counts = [2, 3, 4, 5, 6];
	const handSize = $derived(6 - players);

	function submit(e: Event) {
		e.preventDefault();
		onstart({
			players,
			difficulty,
			openHands: hands === 'default' ? null : hands === 'open',
			names: names.slice(0, players).map((n) => n.trim())
		});
	}
</script>

<form class="setup panel" onsubmit={submit}>
	<h1>Pass-and-play</h1>
	<p class="muted">
		One device, everyone takes turns. The rules engine runs in this browser, so nothing is sent
		anywhere.
	</p>

	<fieldset>
		<legend>Players</legend>
		<div class="counts" role="radiogroup" aria-label="Number of players">
			{#each counts as n (n)}
				<button
					type="button"
					class="btn"
					class:on={players === n}
					role="radio"
					aria-checked={players === n}
					onclick={() => (players = n)}>{n}</button
				>
			{/each}
		</div>
		<p class="muted small">Each player starts with {handSize} card{handSize === 1 ? '' : 's'} ({players} players: 6 minus {players}).</p>
		<div class="names">
			{#each Array.from({ length: players }, (_, i) => i) as i (i)}
				<label class="field">
					Name for seat {i + 1}
					<input
						type="text"
						maxlength={MAX_NAME_LENGTH}
						placeholder={defaultSeatName(i)}
						bind:value={names[i]}
					/>
				</label>
			{/each}
		</div>
	</fieldset>

	<fieldset>
		<legend>Difficulty</legend>
		{#each DIFFICULTIES as d (d)}
			<label class="opt">
				<input type="radio" name="difficulty" value={d} bind:group={difficulty} />
				<span>
					<strong>{d}</strong>
					<span class="muted">
						{d === 'Introductory' ? 'Four epidemics' : d === 'Standard' ? 'Five epidemics' : 'Six epidemics'}
					</span>
				</span>
			</label>
		{/each}
	</fieldset>

	<label class="field">
		Hands
		<select bind:value={hands}>
			<option value="default">Default (open only on Introductory)</option>
			<option value="open">Open: every hand is visible</option>
			<option value="private">Private: a hand-over screen hides each hand</option>
		</select>
	</label>

	<button type="submit" class="btn primary big">Deal the cards</button>
</form>

<style>
	.setup {
		max-width: 36rem;
		margin: 1rem auto;
		display: grid;
		gap: 0.9rem;
	}

	h1 {
		font-size: 1.6rem;
		margin: 0;
	}

	p {
		margin: 0;
	}

	.small {
		font-size: 0.85rem;
	}

	fieldset {
		border: 1px solid var(--border);
		border-radius: 8px;
		margin: 0;
		padding: 0.6rem 0.9rem 0.8rem;
		display: grid;
		gap: 0.5rem;
	}

	legend {
		padding: 0 0.3rem;
		color: var(--muted);
	}

	.counts {
		display: flex;
		gap: 0.4rem;
	}

	.counts .btn {
		min-width: 2.8rem;
	}

	.names {
		display: grid;
		gap: 0.5rem;
		grid-template-columns: repeat(auto-fit, minmax(13rem, 1fr));
	}

	.opt {
		display: flex;
		gap: 0.5rem;
		align-items: flex-start;
		cursor: pointer;
	}
</style>
