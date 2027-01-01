<script lang="ts">
	import { untrack } from 'svelte';
	import { fillSeatNames, LOCAL_BOTS } from '#lib/play/bot-names.ts';
	import { MAX_NAME_LENGTH, type LocalSetup } from '#lib/play/session.ts';
	import { DIFFICULTIES, type Difficulty, type Role } from '#lib/play/types.ts';
	import RolePicker from './RolePicker.svelte';
	import Avatar from './ui/Avatar.svelte';
	import BotBadge from './ui/BotBadge.svelte';
	import Icon from './ui/Icon.svelte';

	interface Props {
		initial: LocalSetup;
		onstart: (setup: LocalSetup) => void;
	}

	let { initial, onstart }: Props = $props();

	let players = $state(untrack(() => initial.players));
	let difficulty = $state<Difficulty>(untrack(() => initial.difficulty));
	let names = $state<string[]>(untrack(() => Array.from({ length: 6 }, (_, i) => initial.names[i] ?? '')));
	/** '' is a human seat, otherwise a bot strategy id. */
	let bots = $state<string[]>(untrack(() => Array.from({ length: 6 }, (_, i) => initial.bots?.[i] ?? '')));

	let roleChoice = $state(untrack(() => initial.roleChoice === true));
	let marks = $state<Role[][]>(untrack(() => Array.from({ length: 6 }, (_, i) => initial.rolePreferences?.[i] ?? [])));

	/** The name each seat will have, including the ones unnamed bots get. */
	const seatNames = $derived(fillSeatNames(names, bots, players));

	const counts = [2, 3, 4, 5, 6];
	const handSize = $derived(6 - players);

	const levels: Record<Difficulty, { epidemics: number; text: string }> = {
		Introductory: { epidemics: 4, text: 'Four epidemics. A gentle first game.' },
		Standard: { epidemics: 5, text: 'Five epidemics. A fair fight with room to recover.' },
		Heroic: { epidemics: 6, text: 'Six epidemics. Every mistake is expensive.' }
	};

	function submit(e: Event) {
		e.preventDefault();
		onstart({
			players,
			difficulty,
			names: names.slice(0, players).map((n) => n.trim()),
			bots: bots.slice(0, players).map((b) => b || null),
			roleChoice,
			rolePreferences: marks.slice(0, players).map((m) => [...m])
		});
	}
</script>

<form class="setup panel" onsubmit={submit}>
	<header>
		<span class="badge"><Icon name="cards" size={22} /></span>
		<p class="eyebrow">New local game</p>
		<h1>Pass-and-play</h1>
		<p class="muted lead">
			One device, everyone takes turns, and every hand stays on the table for the whole team to plan
			with. Any seat can be played by a bot. The rules engine runs in this browser, so nothing is sent
			anywhere.
		</p>
	</header>

	<fieldset>
		<legend><span class="step">1</span> Players</legend>
		<div class="counts" role="radiogroup" aria-label="Number of players">
			{#each counts as n (n)}
				<button
					type="button"
					class="count"
					class:on={players === n}
					role="radio"
					aria-checked={players === n}
					onclick={() => (players = n)}>{n}</button
				>
			{/each}
		</div>
		<div class="deal">
			<span class="fan" aria-hidden="true">
				{#each Array.from({ length: Math.min(handSize, 4) }, (_, i) => i) as i (i)}
					<i style:--i={i} style:--n={Math.min(handSize, 4)}></i>
				{/each}
				{#if handSize === 0}<i class="none"></i>{/if}
			</span>
			<p class="small">
				<strong>House rule:</strong> each player starts with {handSize} card{handSize === 1 ? '' : 's'}
				(6 minus {players} players).
			</p>
		</div>
		<div class="names">
			{#each Array.from({ length: players }, (_, i) => i) as i (i)}
				<div class="seat">
					<div class="face">
						{#if bots[i]}<BotBadge name={seatNames[i]} bot={{ strategy: bots[i] }} />{/if}
						<Avatar name={names[i].trim() || (bots[i] ? seatNames[i] : String(i + 1))} seat={i} size={38} />
					</div>
					<label class="field">
						Name for seat {i + 1}
						<input
							type="text"
							maxlength={MAX_NAME_LENGTH}
							placeholder={seatNames[i]}
							bind:value={names[i]}
						/>
					</label>
					<label class="field who">
						Played by
						<select bind:value={bots[i]} aria-label={`Who plays seat ${i + 1}`}>
							<option value="">Human</option>
							{#each LOCAL_BOTS as [id, label] (id)}
								<option value={id}>{label}</option>
							{/each}
						</select>
					</label>
				</div>
			{/each}
		</div>
	</fieldset>

	<fieldset>
		<legend><span class="step">2</span> Difficulty</legend>
		<div class="levels">
			{#each DIFFICULTIES as d (d)}
				<label class="level" class:on={difficulty === d}>
					<input type="radio" name="difficulty" value={d} bind:group={difficulty} />
					<span class="t">{d}</span>
					<span class="pips" aria-hidden="true">
						{#each Array.from({ length: 6 }, (_, i) => i) as i (i)}
							<i class:lit={i < levels[d].epidemics}></i>
						{/each}
					</span>
					<span class="d">{levels[d].text}</span>
				</label>
			{/each}
		</div>
	</fieldset>

	<fieldset>
		<legend><span class="step">3</span> Roles</legend>
		<label class="toggle">
			<input type="checkbox" data-testid="role-choice-toggle" bind:checked={roleChoice} />
			<span>
				<strong>Players choose roles</strong> (optional house rule). Mark the roles each seat would play;
				everyone gets a different role from their marks whenever the marks allow it. Otherwise roles are
				dealt at random.
			</span>
		</label>
		{#if roleChoice}
			<div class="marks">
				{#each Array.from({ length: players }, (_, i) => i) as i (i)}
					{@const who = seatNames[i]}
					<div class="seat-marks">
						<p class="small who-marks">
							<strong>{who}</strong>
							{#if bots[i]}<BotBadge name={who} bot={{ strategy: bots[i] }} />{/if}
						</p>
						<RolePicker
							selected={marks[i]}
							label={`Roles ${who} would play`}
							onchange={(roles) => (marks[i] = roles)}
						/>
					</div>
				{/each}
			</div>
		{/if}
	</fieldset>

	<button type="submit" class="btn primary big deal-btn">
		<Icon name="cards" size={18} /> Deal the cards
	</button>
</form>

<style>
	.setup {
		max-width: 40rem;
		margin: 0.6rem auto;
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: 1.3rem;
		padding: 1.5rem 1.4rem 1.6rem;
		border-radius: var(--radius-lg);
	}

	header {
		display: grid;
		justify-items: center;
		text-align: center;
	}

	.badge {
		display: inline-grid;
		place-items: center;
		width: 3rem;
		height: 3rem;
		border-radius: 14px;
		background: color-mix(in srgb, var(--accent) 16%, var(--panel-2));
		color: var(--accent-text);
		box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--accent) 34%, transparent);
		margin-bottom: 0.6rem;
	}

	.eyebrow {
		margin: 0 0 0.2rem;
		font-size: 0.74rem;
		font-weight: 800;
		letter-spacing: 0.18em;
		text-transform: uppercase;
		color: var(--accent-text);
	}

	h1 {
		margin: 0 0 0.35rem;
		font-size: 2rem;
	}

	.lead {
		margin: 0;
		max-width: 28rem;
		line-height: 1.5;
	}

	p {
		margin: 0;
	}

	.small {
		font-size: 0.88rem;
		line-height: 1.45;
	}

	fieldset {
		border: 0;
		background: none;
		margin: 0;
		padding: 0;
		min-width: 0;
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: 0.8rem;
	}

	legend {
		display: flex;
		align-items: center;
		gap: 0.55rem;
		padding: 0;
		margin-bottom: 0.7rem;
		font-family: var(--font-display);
		font-size: 1.2rem;
		font-weight: 650;
		letter-spacing: 0;
		text-transform: none;
		color: var(--fg-strong);
	}

	.step {
		display: inline-grid;
		place-items: center;
		width: 1.55rem;
		height: 1.55rem;
		border-radius: 50%;
		font-family: var(--font);
		font-size: 0.8rem;
		font-weight: 800;
		background: var(--accent);
		color: var(--accent-ink);
	}

	.counts {
		display: grid;
		grid-template-columns: repeat(5, minmax(0, 1fr));
		gap: 0.5rem;
	}

	.count {
		min-height: 3.4rem;
		border-radius: var(--radius);
		border: 1px solid var(--border-strong);
		background: linear-gradient(180deg, color-mix(in srgb, white 5%, var(--panel-2)), var(--panel-2));
		font-family: var(--font-display);
		font-size: 1.6rem;
		font-weight: 700;
		color: var(--fg);
		cursor: pointer;
		transition:
			transform 0.14s var(--ease),
			border-color 0.14s var(--ease),
			background 0.14s var(--ease),
			box-shadow 0.14s var(--ease);
	}

	.count:hover {
		transform: translateY(-2px);
		border-color: var(--accent);
	}

	.count.on {
		background: linear-gradient(180deg, var(--accent-hi), var(--accent));
		border-color: var(--accent-lo);
		color: var(--accent-ink);
		box-shadow: var(--shadow-sm), 0 0 18px -4px color-mix(in srgb, var(--accent) 60%, transparent);
	}

	.deal {
		display: flex;
		align-items: center;
		gap: 0.9rem;
		padding: 0.65rem 0.9rem;
		border-radius: var(--radius);
		border: 1px dashed var(--border-strong);
		background: color-mix(in srgb, var(--bg-elev) 60%, transparent);
	}

	.fan {
		position: relative;
		flex: none;
		width: 4.6rem;
		height: 3rem;
	}

	.fan i {
		position: absolute;
		left: 50%;
		bottom: 0;
		width: 1.7rem;
		height: 2.4rem;
		margin-left: -0.85rem;
		border-radius: 5px;
		border: 1px solid color-mix(in srgb, black 35%, var(--accent));
		background:
			radial-gradient(circle at 50% 50%, color-mix(in srgb, var(--accent) 80%, transparent) 0 0.2rem, transparent 0.22rem),
			linear-gradient(160deg, var(--panel-3), var(--bg-elev));
		box-shadow: 0 2px 5px rgba(0, 0, 0, 0.4);
		transform-origin: 50% 120%;
		rotate: calc((var(--i) - (var(--n) - 1) / 2) * 15deg);
		transition: rotate 0.2s var(--ease);
	}

	.fan .none {
		rotate: 0deg;
		border-style: dashed;
		background: transparent;
		box-shadow: none;
		opacity: 0.6;
	}

	.names {
		display: grid;
		gap: 0.6rem 0.9rem;
		grid-template-columns: repeat(auto-fit, minmax(min(20rem, 100%), 1fr));
	}

	.seat {
		display: flex;
		align-items: flex-end;
		gap: 0.6rem;
	}

	.face {
		display: grid;
		justify-items: center;
		gap: 0.3rem;
		width: 38px;
		margin-bottom: 0.3rem;
	}

	.seat .field {
		flex: 1;
		min-width: 0;
	}

	.seat .field.who {
		flex: none;
		min-width: 8.5rem;
	}

	/* Too narrow for the name and the player select side by side: the select drops below the
	   name, lined up with it. */
	@media (max-width: 379px) {
		.seat {
			flex-wrap: wrap;
		}

		.seat .field.who {
			flex: 1 1 100%;
			margin-left: calc(38px + 0.6rem);
		}
	}

	.levels {
		display: grid;
		gap: 0.6rem;
		grid-template-columns: repeat(auto-fit, minmax(11rem, 1fr));
	}

	.level {
		position: relative;
		display: grid;
		align-content: start;
		gap: 0.35rem;
		padding: 0.85rem 0.9rem 0.95rem;
		border-radius: var(--radius);
		border: 1px solid var(--border-strong);
		background: linear-gradient(180deg, color-mix(in srgb, white 4%, var(--panel-2)), var(--panel-2));
		cursor: pointer;
		transition:
			transform 0.16s var(--ease),
			border-color 0.16s var(--ease),
			box-shadow 0.16s var(--ease);
	}

	.level:hover {
		transform: translateY(-2px);
		border-color: var(--accent);
	}

	.level.on {
		border-color: var(--accent);
		background: linear-gradient(180deg, color-mix(in srgb, var(--accent) 16%, var(--panel-2)), var(--panel-2));
		box-shadow:
			inset 0 0 0 1px var(--accent),
			0 0 22px -8px color-mix(in srgb, var(--accent) 55%, transparent);
	}

	.level:has(input:focus-visible) {
		outline: 2px solid var(--focus);
		outline-offset: 2px;
	}

	.level input {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
		margin: 0;
		opacity: 0;
		cursor: pointer;
	}

	.t {
		font-family: var(--font-display);
		font-size: 1.2rem;
		font-weight: 700;
		color: var(--fg-strong);
	}

	.pips {
		display: inline-flex;
		gap: 0.25rem;
	}

	.pips i {
		width: 0.62rem;
		height: 0.62rem;
		border-radius: 50%;
		border: 1px solid var(--border-strong);
		background: transparent;
	}

	.pips i.lit {
		background: var(--disease-red);
		border-color: color-mix(in srgb, black 30%, var(--disease-red));
		box-shadow: 0 0 6px color-mix(in srgb, var(--disease-red) 55%, transparent);
	}

	.d {
		font-size: 0.86rem;
		line-height: 1.4;
		color: var(--muted);
	}

	.toggle {
		display: flex;
		align-items: flex-start;
		gap: 0.6rem;
		font-size: 0.88rem;
		line-height: 1.45;
		cursor: pointer;
	}

	.toggle input {
		margin-top: 0.2rem;
	}

	.marks {
		display: grid;
		gap: 1.3rem;
	}

	.who-marks {
		--hit-shift: 0.45rem;
		display: flex;
		align-items: center;
		gap: 0.4rem;
	}

	.seat-marks p {
		margin-bottom: 0.35rem;
	}

	.deal-btn {
		width: 100%;
		min-height: 3.2rem;
		font-size: 1.1rem;
	}
</style>
