<script lang="ts">
	import { resolve } from '$app/paths';
	import { DIFFICULTIES, type Difficulty } from '#lib/play/types.ts';
	import type { OnlineController } from '#lib/play/online-controller.svelte.ts';
	import { lossText } from '#lib/game/info.ts';
	import { toasts } from '#lib/play/toasts.svelte.ts';
	import Avatar from './ui/Avatar.svelte';
	import BotBadge from './ui/BotBadge.svelte';
	import Icon from './ui/Icon.svelte';
	import RoleBadge from './ui/RoleBadge.svelte';
	import RolePicker from './RolePicker.svelte';
	import { ROLE_INFO } from '#lib/game/info.ts';
	import { marksText } from '#lib/game/role-choice.ts';
	import { rememberBots } from '#lib/play/bot-info.svelte.ts';
	import { meta, type BotMeta } from '#lib/play/rest-client.ts';
	import { onMount } from 'svelte';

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
		typeof window === 'undefined' ? '' : `${window.location.origin}${resolve(`play/${ctrl.code}`)}`
	);

	const difficultyInfo: Record<Difficulty, { epidemics: number; text: string }> = {
		Introductory: { epidemics: 4, text: 'Four epidemics.' },
		Standard: { epidemics: 5, text: 'Five epidemics.' },
		Heroic: { epidemics: 6, text: 'Six epidemics.' }
	};

	const connection = $derived(
		ctrl.status === 'open'
			? { text: 'Connected', cls: 'ok' }
			: ctrl.status === 'ended'
				? { text: 'Disconnected', cls: 'bad' }
				: { text: ctrl.status === 'reconnecting' ? 'Reconnecting' : 'Connecting', cls: 'warn' }
	);

	/** Bots the server offers; fetched once, older servers have none. */
	let bots = $state<BotMeta[]>([]);
	let botChoice = $state('');
	onMount(() => {
		meta()
			.then((m) => {
				bots = m.bots ?? [];
				rememberBots(bots);
				botChoice = (bots.find((b) => b.default) ?? bots[0])?.strategy ?? '';
			})
			.catch(() => (bots = []));
	});
	const roleChoice = $derived(lobby?.role_choice === true);
	const myMarks = $derived(me.role === 'player' ? (lobby?.players.find((p) => p.slot === me.index)?.role_preferences ?? []) : []);
	const freeSlots = $derived(slots.filter((p) => p === null).length);

	let copied = $state<'link' | 'code' | null>(null);
	let copyTimer: ReturnType<typeof setTimeout> | undefined;

	async function copy(text: string, what: 'link' | 'code') {
		const label = what === 'link' ? 'Link' : 'Code';
		try {
			await navigator.clipboard.writeText(text);
			toasts.info(`${label} copied.`);
			copied = what;
			clearTimeout(copyTimer);
			copyTimer = setTimeout(() => (copied = null), 1800);
		} catch {
			toasts.error(`Could not copy automatically. ${label}: ${text}`);
		}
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
			<div class="head">
				<h2>Room</h2>
				<span class="conn {connection.cls}" role="status">
					<i aria-hidden="true"></i>{connection.text}
				</span>
			</div>
			<div class="codebox">
				<p class="code" aria-label="Room code {ctrl.code.split('').join(' ')}">{ctrl.code}</p>
				<button type="button" class="btn" onclick={() => copy(ctrl.code, 'code')}>
					<Icon name={copied === 'code' ? 'check' : 'copy'} size={16} />
					{copied === 'code' ? 'Copied' : 'Copy code'}
				</button>
			</div>
			<p class="muted small">Friends can join with this code or the link below.</p>
			{#if lobby.rated}
				<p class="small" data-testid="rated-note">
					<strong>Rated room.</strong> Humans only: adding a bot makes it casual.
				</p>
			{/if}
			<div class="row">
				<span class="linkfield">
					<Icon name="link" size={16} />
					<input type="text" readonly value={link} aria-label="Join link" onfocus={(e) => e.currentTarget.select()} />
				</span>
				<button type="button" class="btn primary" onclick={() => copy(link, 'link')}>
					<Icon name={copied === 'link' ? 'check' : 'copy'} size={16} />
					{copied === 'link' ? 'Copied' : 'Copy link'}
				</button>
			</div>
			<p class="muted small">
				A room that sits idle in the lobby is dropped
				{#if lobby.idle_timeout_secs}after about {Math.max(1, Math.round(lobby.idle_timeout_secs / 60))} minutes{/if}.
			</p>
			{#if outcomeText()}<p class="small outcome">{outcomeText()}</p>{/if}
		</section>

		<section class="panel" aria-label="Players">
			<h2>Players ({seated} of {lobby.max_players})</h2>
			<ul class="slots">
				{#each slots as player, i (i)}
					<li class:mine={me.role === 'player' && me.index === i} class:open={!player}>
						{#if player}
							<Avatar name={player.name} seat={i} size={38} online={player.connected} />
							<span class="name">
								<span class="nm">{player.name}</span>
								{#if player.bot}
									<BotBadge name={player.name} bot={{ strategy: player.bot, standIn: player.bot_takeover === true }} />
								{/if}
								{#if lobby.creator === i}<span class="chip">Host</span>{/if}
								{#if me.role === 'player' && me.index === i}<span class="chip you">You</span>{/if}
								{#if !player.connected && !player.bot}
									<span class="chip away">
										Away{player.disconnect_secs !== null ? ` ${player.disconnect_secs}s` : ''}
									</span>
								{/if}
								{#if roleChoice}
									{@const marks = player.role_preferences ?? []}
									<span class="marks" data-testid="seat-marks" title={marksText(marks)}>
										<span class="sr-only">Would accept: </span>
										{#each marks as r (r)}
											<span class="mark"><RoleBadge role={r} size={18} />{ROLE_INFO[r].name}</span>
										{:else}
											<span class="mark any">Any role</span>
										{/each}
									</span>
								{/if}
							</span>
							{#if ctrl.isHost && lobby.creator !== i}
								<span class="ops">
									{#if !player.bot}
										<button type="button" class="btn small ghost" disabled={!ctrl.connected} onclick={() => ctrl.promoteHost(i)}>
											Make host
										</button>
									{/if}
									<button type="button" class="btn small danger" disabled={!ctrl.connected} onclick={() => ctrl.kickPlayer(i)}>
										Remove
									</button>
								</span>
							{/if}
						{:else}
							<Avatar name="" seat={i} size={38} empty />
							<span class="name muted"><span class="nm">Open seat</span><span class="num">Seat {i + 1}</span></span>
							<button type="button" class="btn small" disabled={!ctrl.connected} onclick={() => ctrl.takeSlot(i)}>
								{me.role === 'player' ? 'Move here' : 'Take seat'}
							</button>
						{/if}
					</li>
				{/each}
			</ul>
			{#if roleChoice && me.role === 'player'}
				<div class="mine-roles">
					<h3>Roles you would play</h3>
					<RolePicker
						selected={myMarks}
						label="Roles you would play"
						disabled={!ctrl.connected}
						onchange={(roles) => ctrl.setRolePreferences(roles)}
					/>
				</div>
			{/if}
			{#if ctrl.isHost && bots.length > 0 && freeSlots > 0}
				<div class="addbot">
					<label class="field">
						Add a bot
						<select bind:value={botChoice}>
							{#each bots as b (b.strategy)}
								<option value={b.strategy} title={b.description}>{b.label}</option>
							{/each}
						</select>
					</label>
					<button
						type="button"
						class="btn small"
						data-testid="add-bot"
						disabled={!ctrl.connected || !botChoice}
						onclick={() => ctrl.addBot(botChoice)}>Add bot</button
					>
				</div>
				{#if lobby.rated}
					<p class="muted small">Adding a bot makes this room casual (not rated).</p>
				{/if}
			{/if}
			{#if me.role === 'player'}
				<button type="button" class="btn small ghost" disabled={!ctrl.connected} onclick={() => ctrl.becomeSpectator()}>
					Give up my seat and watch instead
				</button>
			{/if}
			{#if lobby.spectators.length}
				<h3><Icon name="eye" size={15} /> Watching</h3>
				<ul class="spectators">
					{#each lobby.spectators as s (s.idx)}
						<li>
							<span class="name">
								<span class="nm">{s.name}</span>
								{#if me.role === 'spectator' && me.index === s.idx}<span class="chip you">You</span>{/if}
								{#if !s.connected}<span class="chip away">Away</span>{/if}
							</span>
							{#if ctrl.isHost}
								<button type="button" class="btn small danger" disabled={!ctrl.connected} onclick={() => ctrl.kickSpectator(s.idx)}>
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
					<div class="levels">
						{#each DIFFICULTIES as d (d)}
							<label class="level" class:on={lobby.difficulty === d}>
								<input
									type="radio"
									name="difficulty"
									value={d}
									checked={lobby.difficulty === d}
									disabled={!ctrl.connected}
									onchange={() => ctrl.setDifficulty(d)}
								/>
								<span class="t">{d}</span>
								<span class="pips" aria-hidden="true">
									{#each Array.from({ length: 6 }, (_, k) => k) as k (k)}
										<i class:lit={k < difficultyInfo[d].epidemics}></i>
									{/each}
								</span>
								<span class="d">{difficultyInfo[d].text}</span>
							</label>
						{/each}
					</div>
				</fieldset>
				<p class="muted small rule">
					House rule: each player starts with 6 minus the number of players in cards. Every hand is
					visible to the whole table, spectators included.
				</p>
				<label class="toggle" class:off={lobby.rated}>
					<input
						type="checkbox"
						data-testid="role-choice-toggle"
						checked={roleChoice}
						disabled={!ctrl.connected || lobby.rated}
						onchange={(e) => ctrl.setRoleChoice(e.currentTarget.checked)}
					/>
					<span>
						<strong>Players choose roles</strong> (optional house rule). Each player marks the roles they
						would play; everyone gets a different role from their marks whenever the marks allow it.
						{#if lobby.rated}Not available in rated rooms: rated games always deal random roles.{/if}
					</span>
				</label>
				<button type="button" class="btn primary big" disabled={!canStart || !ctrl.connected} onclick={() => ctrl.startGame()}>
					<Icon name="cards" size={18} /> Start game
				</button>
				{#if !canStart}
					<p class="muted small">At least {lobby.min_players} seated players are needed.</p>
				{/if}
			{:else}
				<dl>
					<dt>Difficulty</dt>
					<dd>{lobby.difficulty}</dd>
					<dt>Hands</dt>
					<dd>Open: everyone sees every hand</dd>
					<dt>Roles</dt>
					<dd>{roleChoice ? 'Dealt from each player\u2019s marks (house rule)' : 'Random'}</dd>
				</dl>
				<p class="waiting"><Icon name="hourglass" size={18} /> Waiting for the host to start the game.</p>
			{/if}
		</section>
	</div>
{/if}

<style>
	.lobby {
		display: grid;
		gap: 1rem;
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

	.head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 0.6rem;
		margin-bottom: 0.5rem;
	}

	.head h2 {
		margin: 0;
	}

	.conn {
		display: inline-flex;
		align-items: center;
		gap: 0.4rem;
		padding: 0.2rem 0.65rem;
		border-radius: 999px;
		font-size: 0.78rem;
		font-weight: 700;
		border: 1px solid currentColor;
		color: var(--warn);
	}

	.conn i {
		width: 0.5rem;
		height: 0.5rem;
		border-radius: 50%;
		background: currentColor;
	}

	.conn.ok {
		color: var(--good);
	}

	.conn.warn i {
		animation: pulse-ring 1.4s ease-out infinite;
	}

	.conn.bad {
		color: var(--bad);
	}

	.codebox {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: 0.8rem;
		padding: 0.7rem 1rem;
		margin-bottom: 0.7rem;
		border-radius: var(--radius);
		border: 1px solid var(--border-strong);
		background:
			radial-gradient(120% 140% at 0% 0%, color-mix(in srgb, var(--accent) 14%, transparent), transparent 60%),
			var(--bg-elev);
		box-shadow: inset 0 1px 0 var(--hairline-hi);
	}

	.code {
		margin: 0;
		font-family: var(--mono);
		font-size: clamp(2rem, 9vw, 3rem);
		font-weight: 800;
		letter-spacing: 0.3em;
		padding-left: 0.15em;
		line-height: 1.1;
		color: var(--accent-text);
		text-shadow: 0 0 22px color-mix(in srgb, var(--accent) 35%, transparent);
	}

	.row {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
		align-items: center;
		margin: 0.5rem 0 0.7rem;
	}

	.linkfield {
		flex: 1 1 14rem;
		min-width: 0;
		display: flex;
		align-items: center;
		gap: 0.5rem;
		padding-left: 0.75rem;
		border: 1px solid var(--border-strong);
		border-radius: var(--radius-sm);
		background: var(--bg-elev);
		color: var(--muted);
	}

	.linkfield:focus-within {
		border-color: var(--focus);
		outline: 2px solid var(--focus);
		outline-offset: 1px;
	}

	.linkfield input {
		flex: 1;
		min-width: 0;
		border: 0;
		background: transparent;
		box-shadow: none;
		outline: none;
		padding-left: 0;
		font-size: 0.9rem;
	}

	.small {
		font-size: 0.85rem;
		line-height: 1.45;
	}

	p {
		margin-top: 0;
	}

	.outcome {
		margin-bottom: 0;
		color: var(--fg-strong);
	}

	.slots,
	.spectators {
		list-style: none;
		margin: 0 0 0.8rem;
		padding: 0;
		display: grid;
		gap: 0.45rem;
	}

	.slots li,
	.spectators li {
		display: flex;
		align-items: center;
		gap: 0.7rem;
		padding: 0.5rem 0.65rem;
		border: 1px solid var(--border);
		border-radius: var(--radius);
		background: linear-gradient(180deg, color-mix(in srgb, white 4%, var(--panel-2)), var(--panel-2));
		transition: border-color 0.15s var(--ease);
	}

	.slots li.open {
		background: transparent;
		border-style: dashed;
	}

	.spectators li {
		justify-content: space-between;
	}

	.slots li.mine {
		border-color: var(--accent);
		box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--accent) 50%, transparent);
	}

	.name {
		flex: 1;
		display: inline-flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.2rem 0.4rem;
		min-width: 0;
		overflow-wrap: anywhere;
	}

	.nm {
		font-weight: 650;
	}

	.num {
		font-size: 0.78rem;
		color: var(--muted);
	}

	.ops {
		display: inline-flex;
		flex-wrap: wrap;
		justify-content: flex-end;
		gap: 0.3rem;
	}

	/* Too narrow for a name beside two buttons: they go below it. */
	@media (max-width: 480px) {
		.slots li:has(.ops .ghost) {
			flex-wrap: wrap;
		}

		.slots li:has(.ops .ghost) .name {
			flex-basis: calc(100% - 38px - 0.7rem);
		}

		.slots li:has(.ops .ghost) .ops {
			width: 100%;
		}
	}

	.chip.you {
		color: var(--accent-text);
		border-color: color-mix(in srgb, var(--accent) 55%, transparent);
	}

	.away {
		color: var(--warn);
		border-color: var(--warn);
	}

	.addbot {
		display: flex;
		align-items: flex-end;
		gap: 0.5rem;
		margin: 0.2rem 0 0.6rem;
	}

	.addbot .field {
		flex: 1;
		min-width: 0;
	}

	h3 {
		display: flex;
		align-items: center;
		gap: 0.4rem;
		font-size: 0.85rem;
		margin: 0.9rem 0 0.5rem;
		color: var(--muted);
	}

	fieldset {
		border: 0;
		background: none;
		margin: 0 0 0.9rem;
		padding: 0;
		min-width: 0;
	}

	legend {
		padding: 0;
		margin-bottom: 0.5rem;
		font-size: 0.78rem;
		font-weight: 800;
		letter-spacing: 0.12em;
		text-transform: uppercase;
		color: var(--muted);
	}

	.levels {
		display: grid;
		gap: 0.5rem;
	}

	.level {
		position: relative;
		display: grid;
		grid-template-columns: 1fr auto;
		align-items: center;
		gap: 0.15rem 0.6rem;
		padding: 0.6rem 0.8rem;
		border-radius: var(--radius);
		border: 1px solid var(--border-strong);
		background: linear-gradient(180deg, color-mix(in srgb, white 4%, var(--panel-2)), var(--panel-2));
		cursor: pointer;
		transition:
			border-color 0.15s var(--ease),
			box-shadow 0.15s var(--ease),
			transform 0.15s var(--ease);
	}

	.level:hover {
		border-color: var(--accent);
	}

	.level.on {
		border-color: var(--accent);
		background: linear-gradient(180deg, color-mix(in srgb, var(--accent) 15%, var(--panel-2)), var(--panel-2));
		box-shadow: inset 0 0 0 1px var(--accent);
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
		font-size: 1.1rem;
		font-weight: 700;
		color: var(--fg-strong);
	}

	.pips {
		display: inline-flex;
		gap: 0.22rem;
	}

	.pips i {
		width: 0.55rem;
		height: 0.55rem;
		border-radius: 50%;
		border: 1px solid var(--border-strong);
	}

	.pips i.lit {
		background: var(--disease-red);
		border-color: color-mix(in srgb, black 30%, var(--disease-red));
	}

	.d {
		grid-column: 1 / -1;
		font-size: 0.84rem;
		color: var(--muted);
	}

	.rule {
		margin-bottom: 0.9rem;
	}

	.toggle {
		display: flex;
		align-items: flex-start;
		gap: 0.55rem;
		margin: 0 0 0.9rem;
		font-size: 0.85rem;
		line-height: 1.45;
		cursor: pointer;
	}

	.toggle input {
		margin-top: 0.2rem;
	}

	.toggle.off {
		color: var(--muted);
		cursor: not-allowed;
	}

	.marks {
		flex-basis: 100%;
		display: flex;
		flex-wrap: wrap;
		gap: 0.25rem 0.5rem;
		font-size: 0.76rem;
		color: var(--muted);
	}

	.mark {
		display: inline-flex;
		align-items: center;
		gap: 0.25rem;
	}

	.mark.any {
		font-style: italic;
	}

	.mine-roles {
		margin: 0 0 0.8rem;
	}

	.mine-roles h3 {
		margin-top: 0.2rem;
	}

	dl {
		display: grid;
		grid-template-columns: auto 1fr;
		gap: 0.4rem 1rem;
		margin: 0 0 0.9rem;
	}

	dt {
		color: var(--muted);
	}

	dd {
		margin: 0;
		font-weight: 650;
	}

	.waiting {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		margin: 0;
		padding: 0.7rem 0.9rem;
		border-radius: var(--radius);
		border: 1px dashed var(--border-strong);
		color: var(--muted);
	}
</style>
