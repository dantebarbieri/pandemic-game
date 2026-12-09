<script lang="ts">
	import { DIFFICULTIES, type Difficulty } from '#lib/play/types.ts';
	import type { OnlineController } from '#lib/play/online-controller.svelte.ts';
	import { lossText } from '#lib/game/info.ts';
	import { toasts } from '#lib/play/toasts.svelte.ts';

	interface Props {
		ctrl: OnlineController;
	}

	let { ctrl }: Props = $props();

	const lobby = $derived(ctrl.lobby);
	const me = $derived(ctrl.me);
	const slots = $derived(
		lobby ? Array.from({ length: lobby.max_players }, (_, i) => lobby.players.find((p) => p.slot === i) ?? null) : []
	);
	const seated = $derived(lobby?.players.length ?? 0);
	const canStart = $derived(ctrl.isHost && lobby !== null && seated >= lobby.min_players);

	const link = $derived(
		typeof window === 'undefined' ? '' : `${window.location.origin}/play/${ctrl.code}`
	);

	const difficultyText: Record<Difficulty, string> = {
		Introductory: 'Four epidemics. Hands are open by default.',
		Standard: 'Five epidemics.',
		Heroic: 'Six epidemics.'
	};

	const handsValue = $derived(
		lobby?.open_hands === null || lobby === null ? 'default' : lobby.open_hands ? 'open' : 'private'
	);

	async function copy(text: string, what: string) {
		try {
			await navigator.clipboard.writeText(text);
			toasts.info(`${what} copied.`);
		} catch {
			toasts.error(`Could not copy automatically. ${what}: ${text}`);
		}
	}

	function onHands(e: Event) {
		const v = (e.currentTarget as HTMLSelectElement).value;
		ctrl.setOpenHands(v === 'default' ? null : v === 'open');
	}

	function outcomeText(): string {
		const o = lobby?.last_outcome;
		if (!o) return '';
		return o === 'Won' ? 'Last game: won.' : `Last game: lost. ${lossText(o.Lost.reason)}`;
	}
</script>

{#if lobby}
	<div class="lobby">
		<section class="panel share" aria-label="Invite">
			<h2>Room</h2>
			<p class="code" aria-label="Room code {ctrl.code.split('').join(' ')}">{ctrl.code}</p>
			<p class="muted small">Friends can join with this code or the link below.</p>
			<div class="row">
				<input type="text" readonly value={link} aria-label="Join link" onfocus={(e) => e.currentTarget.select()} />
				<button type="button" class="btn" onclick={() => copy(link, 'Link')}>Copy link</button>
				<button type="button" class="btn ghost" onclick={() => copy(ctrl.code, 'Code')}>Copy code</button>
			</div>
			<p class="muted small">
				Rooms live only in server memory: they disappear when the server restarts or after sitting idle
				{#if lobby.idle_timeout_secs}(about {Math.max(1, Math.round(lobby.idle_timeout_secs / 60))} minutes){/if}.
			</p>
			{#if outcomeText()}<p class="small">{outcomeText()}</p>{/if}
		</section>

		<section class="panel" aria-label="Players">
			<h2>Players ({seated} of {lobby.max_players})</h2>
			<ul class="slots">
				{#each slots as player, i (i)}
					<li class:mine={me.role === 'player' && me.index === i}>
						<span class="num" aria-hidden="true">{i + 1}</span>
						{#if player}
							<span class="name">
								{player.name}
								{#if lobby.creator === i}<span class="chip">Host</span>{/if}
								{#if me.role === 'player' && me.index === i}<span class="chip">You</span>{/if}
								{#if !player.connected}
									<span class="chip away">
										Away{player.disconnect_secs !== null ? ` ${player.disconnect_secs}s` : ''}
									</span>
								{/if}
							</span>
							{#if ctrl.isHost && lobby.creator !== i}
								<span class="ops">
									<button type="button" class="btn small ghost" onclick={() => ctrl.promoteHost(i)}>
										Make host
									</button>
									<button type="button" class="btn small danger" onclick={() => ctrl.kickPlayer(i)}>
										Remove
									</button>
								</span>
							{/if}
						{:else}
							<span class="name muted">Open seat</span>
							<button type="button" class="btn small" onclick={() => ctrl.takeSlot(i)}>
								{me.role === 'player' ? 'Move here' : 'Take seat'}
							</button>
						{/if}
					</li>
				{/each}
			</ul>
			{#if me.role === 'player'}
				<button type="button" class="btn small ghost" onclick={() => ctrl.becomeSpectator()}>
					Give up my seat and watch instead
				</button>
			{/if}
			{#if lobby.spectators.length}
				<h3>Watching</h3>
				<ul class="spectators">
					{#each lobby.spectators as s (s.idx)}
						<li>
							<span>
								{s.name}
								{#if me.role === 'spectator' && me.index === s.idx}<span class="chip">You</span>{/if}
								{#if !s.connected}<span class="chip away">Away</span>{/if}
							</span>
							{#if ctrl.isHost}
								<button type="button" class="btn small danger" onclick={() => ctrl.kickSpectator(s.idx)}>
									Remove
								</button>
							{/if}
						</li>
					{/each}
				</ul>
			{/if}
		</section>

		<section class="panel" aria-label="Game settings">
			<h2>Settings</h2>
			{#if ctrl.isHost}
				<fieldset>
					<legend>Difficulty</legend>
					{#each DIFFICULTIES as d (d)}
						<label class="opt">
							<input
								type="radio"
								name="difficulty"
								value={d}
								checked={lobby.difficulty === d}
								onchange={() => ctrl.setDifficulty(d)}
							/>
							<span><strong>{d}</strong> <span class="muted">{difficultyText[d]}</span></span>
						</label>
					{/each}
				</fieldset>
				<label class="field">
					Hands
					<select value={handsValue} onchange={onHands}>
						<option value="default">Default (open only on Introductory)</option>
						<option value="open">Open: everyone sees every hand</option>
						<option value="private">Private: only you see your hand</option>
					</select>
				</label>
				<button type="button" class="btn primary big" disabled={!canStart} onclick={() => ctrl.startGame()}>
					Start game
				</button>
				{#if !canStart}
					<p class="muted small">At least {lobby.min_players} seated players are needed.</p>
				{/if}
			{:else}
				<dl>
					<dt>Difficulty</dt>
					<dd>{lobby.difficulty}</dd>
					<dt>Hands</dt>
					<dd>
						{lobby.open_hands === null
							? 'Default (open only on Introductory)'
							: lobby.open_hands
								? 'Open'
								: 'Private'}
					</dd>
				</dl>
				<p class="muted">Waiting for the host to start the game.</p>
			{/if}
		</section>
	</div>
{/if}

<style>
	.lobby {
		display: grid;
		gap: 0.9rem;
		grid-template-columns: minmax(0, 1fr);
		max-width: 62rem;
		margin: 0 auto;
	}

	@media (min-width: 860px) {
		.lobby {
			grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
		}

		.share {
			grid-column: 1 / -1;
		}
	}

	.code {
		font-family: var(--mono);
		font-size: 2.4rem;
		font-weight: 800;
		letter-spacing: 0.35em;
		margin: 0 0 0.2rem;
		color: var(--accent);
	}

	.row {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
		align-items: center;
		margin-bottom: 0.6rem;
	}

	.row input {
		flex: 1 1 14rem;
		min-width: 0;
	}

	.small {
		font-size: 0.85rem;
	}

	.slots,
	.spectators {
		list-style: none;
		margin: 0 0 0.8rem;
		padding: 0;
		display: grid;
		gap: 0.4rem;
	}

	.slots li,
	.spectators li {
		display: flex;
		align-items: center;
		gap: 0.6rem;
		padding: 0.4rem 0.6rem;
		border: 1px solid var(--border);
		border-radius: 8px;
		background: var(--panel-2);
	}

	.spectators li {
		justify-content: space-between;
	}

	.slots li.mine {
		border-color: var(--accent);
	}

	.num {
		width: 1.6rem;
		height: 1.6rem;
		display: inline-grid;
		place-items: center;
		border-radius: 50%;
		background: var(--bg-elev);
		font-weight: 700;
		font-size: 0.85rem;
	}

	.name {
		flex: 1;
		display: inline-flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.3rem;
		min-width: 0;
		overflow-wrap: anywhere;
	}

	.ops {
		display: inline-flex;
		gap: 0.3rem;
	}

	.away {
		color: var(--warn);
		border-color: var(--warn);
	}

	h3 {
		font-size: 0.9rem;
		margin: 0.6rem 0 0.4rem;
		color: var(--muted);
	}

	fieldset {
		border: 1px solid var(--border);
		border-radius: 8px;
		margin: 0 0 0.8rem;
		padding: 0.5rem 0.8rem 0.7rem;
	}

	legend {
		padding: 0 0.3rem;
		color: var(--muted);
		font-size: 0.9rem;
	}

	.opt {
		display: flex;
		gap: 0.5rem;
		align-items: flex-start;
		padding: 0.25rem 0;
		cursor: pointer;
	}

	label.field {
		margin-bottom: 0.9rem;
	}

	dl {
		display: grid;
		grid-template-columns: auto 1fr;
		gap: 0.3rem 1rem;
		margin: 0 0 0.8rem;
	}

	dt {
		color: var(--muted);
	}

	dd {
		margin: 0;
	}
</style>
