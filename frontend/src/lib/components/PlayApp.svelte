<script lang="ts">
	import { resolve } from '$app/paths';
	import { onDestroy, onMount, untrack } from 'svelte';
	import { goto, replaceState } from '$app/navigation';
	import { stashReplay } from '#lib/replay/bundle.ts';
	import ReviewPanel from '#lib/replay/ReviewPanel.svelte';
	import { roleName } from '#lib/game/info.ts';
	import { LocalController } from '#lib/play/local-controller.svelte.ts';
	import { OnlineController } from '#lib/play/online-controller.svelte.ts';
	import {
		ApiError,
		createRoom,
		joinRoom,
		normalizeRoomCode,
		roomInfo,
		spectateRoom,
		type MyRoom,
		type RoomInfoResponse
	} from '#lib/play/rest-client.ts';
	import { accounts } from '#lib/play/accounts.svelte.ts';
	import { localHistory } from '#lib/play/local-history-service.ts';
	import { canWatchReplay, seatName } from '#lib/play/seating.ts';
	import {
		accountSeat,
		cleanName,
		loadLocalSetup,
		loadPlayerName,
		clearSession,
		forgetSeat,
		loadSession,
		MAX_NAME_LENGTH,
		rememberedSeat,
		saveLocalSetup,
		savePlayerName,
		saveSession,
		seatKey,
		type LocalSetup as LocalSetupValues,
		type OnlineSession
	} from '#lib/play/session.ts';
	import { connectivity } from '#lib/play/connectivity.svelte.ts';
	import { toasts } from '#lib/play/toasts.svelte.ts';
	import GameScreen from '#lib/components/GameScreen.svelte';
	import Lobby from '#lib/components/Lobby.svelte';
	import LocalSetup from '#lib/components/LocalSetup.svelte';
	import Modal from '#lib/components/Modal.svelte';
	import ShareReplay from '#lib/components/ShareReplay.svelte';
	import Icon from '#lib/components/ui/Icon.svelte';

	interface Props {
		/** Room code from the URL (`/play/ABCD` or `?room=ABCD`), if any. */
		code?: string | null;
		mode?: string | null;
	}

	let { code: urlCode = null, mode = null }: Props = $props();

	type Screen = 'entry' | 'online' | 'local';
	interface Confirm {
		title: string;
		text: string;
		label: string;
		run: () => void;
	}

	let screen = $state<Screen>('entry');
	let online = $state.raw<OnlineController | null>(null);
	let local = $state.raw<LocalController | null>(null);

	let name = $state(loadPlayerName());
	let codeInput = $state(normalizeRoomCode(untrack(() => urlCode ?? '')).slice(0, 4));
	let busy = $state(false);
	let formError = $state<string | null>(null);
	let info = $state<RoomInfoResponse | null>(null);
	let infoError = $state<string | null>(null);
	let resumable = $state<OnlineSession | null>(null);
	let resumeError = $state<string | null>(null);
	let confirm = $state<Confirm | null>(null);
	let infoSeq = 0;
	let rated = $state(false);
	/** Seats the signed-in account holds, possibly opened on another device. */
	let mine = $state<MyRoom[]>([]);

	$effect(() => {
		const account = accounts.account;
		if (!account) {
			mine = [];
			return;
		}
		if (!cleanName(untrack(() => name))) name = account.name.slice(0, MAX_NAME_LENGTH);
		void accounts.rooms().then((rooms) => {
			if (accounts.account?.id === account.id) mine = rooms.filter((r) => r.phase !== 'finished');
		});
	});

	// Signing in is what a seat kept for an account was waiting for.
	$effect(() => {
		if (online?.signIn && accounts.account?.id === online.session.account) online.signedIn();
	});

	/** Replay links of local games saved to the account's history, by game id. */
	let savedReplays = $state<Record<string, string>>({});
	localHistory.onsaved = (id, url) => (savedReplays = { ...savedReplays, [id]: url });

	// Send queued local games once a full account is signed in.
	$effect(() => {
		if (accounts.account?.kind === 'full') void localHistory.flush();
	});

	const normalizedCode = $derived(normalizeRoomCode(codeInput));

	$effect(() => {
		const c = normalizedCode;
		const seq = ++infoSeq;
		info = null;
		infoError = null;
		if (c.length !== 4) return;
		roomInfo(c)
			.then((r) => {
				if (seq === infoSeq) info = r;
			})
			.catch((e: unknown) => {
				if (seq !== infoSeq) return;
				infoError =
					e instanceof ApiError && e.status === 404
						? 'No room with that code. Check the letters and try again.'
						: e instanceof Error
							? e.message
							: String(e);
			});
	});

	let stopLocalHistory: (() => void) | null = null;

	onMount(() => {
		void accounts.init();
		stopLocalHistory = localHistory.start(window);
		if (mode === 'local') {
			void startLocalMode();
			return;
		}
		const stored = loadSession(urlCode ? normalizeRoomCode(urlCode) : undefined);
		if (stored && (!urlCode || stored.code === normalizeRoomCode(urlCode))) {
			enter(stored, false);
		} else {
			resumable = pickResumable();
		}
	});

	onDestroy(() => {
		stopLocalHistory?.();
		localHistory.onsaved = null;
		online?.disconnect();
		local?.dispose();
	});

	function setUrl(path: string) {
		try {
			replaceState(path, {});
		} catch {
			// The router is not ready (or the URL is unchanged); the URL is only cosmetic here.
		}
	}

	function enter(session: OnlineSession, updateUrl = true) {
		online?.disconnect();
		const ctrl = new OnlineController(session);
		ctrl.onseatgone = (party) => void goto(resolve('/party/[id]', { id: party }), { replace: true });
		online = ctrl;
		screen = 'online';
		ctrl.connect();
		if (updateUrl) setUrl(resolve(`play/${session.code}`));
	}

	function fail(e: unknown) {
		formError = e instanceof Error ? e.message : String(e);
	}

	function validName(): string | null {
		const n = cleanName(name);
		if (!n) {
			formError = 'Enter a name first.';
			return null;
		}
		name = n;
		savePlayerName(n);
		return n;
	}

	async function create(e?: Event) {
		e?.preventDefault();
		formError = null;
		const n = validName();
		if (!n || busy) return;
		busy = true;
		try {
			const auth = await accounts.bearer();
			const res = await createRoom(
				{ player_name: n, ...(rated && accounts.canRate ? { rated: true } : {}) },
				undefined,
				auth
			);
			const session: OnlineSession = {
				code: res.room_code,
				...seatKey(res.session_token, accounts.account?.id),
				role: 'player',
				index: res.player_index,
				name: n
			};
			saveSession(session);
			enter(session);
		} catch (err) {
			fail(err);
		} finally {
			busy = false;
		}
	}

	async function join(spectate: boolean) {
		formError = null;
		const n = validName();
		if (!n || busy) return;
		const c = normalizedCode;
		if (c.length !== 4) {
			formError = 'Room codes have four letters.';
			return;
		}
		busy = true;
		try {
			let session: OnlineSession;
			const auth = await accounts.bearer();
			if (spectate) {
				const res = await spectateRoom(c, { player_name: n }, undefined, auth);
				session = {
					code: c,
					...seatKey(res.session_token, accounts.account?.id),
					role: 'spectator',
					index: res.spectator_index,
					name: n
				};
			} else {
				const res = await joinRoom(c, { player_name: n }, undefined, auth);
				session = {
					code: c,
					...seatKey(res.session_token, accounts.account?.id),
					role: 'player',
					index: res.player_index,
					name: n
				};
			}
			saveSession(session);
			enter(session);
		} catch (err) {
			fail(err);
		} finally {
			busy = false;
		}
	}

	/**
	 * The seat to offer on the entry screen: the one for the linked room if this device remembers
	 * it, else this tab's own session, else the most recently used seat. Never connects by itself.
	 */
	function pickResumable(): OnlineSession | null {
		const linked = urlCode ? rememberedSeat(normalizeRoomCode(urlCode)) : null;
		return linked ?? loadSession() ?? rememberedSeat();
	}

	/** orget drops the seat remembered on this device (explicit Leave); other exits keep it. */
	function back(forget = true) {
		online?.leave(forget);
		online = null;
		resumable = forget ? null : pickResumable();
		resumeError = null;
		screen = 'entry';
		formError = null;
		confirm = null;
		setUrl(resolve('play'));
	}

	async function resume() {
		const seat = resumable;
		if (!seat || busy) return;
		busy = true;
		resumeError = null;
		try {
			await roomInfo(seat.code);
		} catch (e) {
			if (e instanceof ApiError && e.status === 404) {
				forgetSeat(seat.code);
				if (loadSession()?.code === seat.code) clearSession();
				resumable = pickResumable();
				resumeError = `Room ${seat.code} no longer exists, so that seat was forgotten. Rooms are kept in memory only and close when idle or when the server restarts.`;
			} else {
				resumeError = `Could not reach room ${seat.code}: ${e instanceof Error ? e.message : String(e)}`;
			}
			return;
		} finally {
			busy = false;
		}
		saveSession(seat);
		resumable = null;
		enter(seat);
	}

	/** Reconnect to a seat this account holds. */
	function resumeMine(room: MyRoom) {
		if (!accounts.account) return;
		const session = accountSeat(room, accounts.account);
		saveSession(session);
		enter(session);
	}

	function forgetResumable() {
		const seat = resumable;
		if (!seat) return;
		forgetSeat(seat.code);
		if (loadSession()?.code === seat.code) clearSession();
		resumeError = null;
		resumable = pickResumable();
	}

	async function startLocalMode() {
		online?.disconnect();
		online = null;
		const ctrl = new LocalController();
		ctrl.onfinish = (submission) => localHistory.enqueue(submission);
		local = ctrl;
		screen = 'local';
		setUrl(resolve('play?mode=local'));
		await ctrl.init();
		if (ctrl.restored) toasts.info('Continuing the game you had in progress.');
	}

	function leaveLocal() {
		local?.dispose();
		local = null;
		screen = 'entry';
		confirm = null;
		setUrl(resolve('play'));
	}

	/** Open the replay viewer on the local game so far. */
	function openLocalReplay(ctrl: LocalController) {
		try {
			const bundle = ctrl.replayBundle();
			if (!bundle) return;
			stashReplay(bundle);
			void goto(resolve('/replay?from=local'));
		} catch (e) {
			toasts.error(e instanceof Error ? e.message : String(e));
		}
	}

	function startLocalGame(setup: LocalSetupValues) {
		saveLocalSetup(setup);
		local?.start(setup);
	}

	async function copyLink(code: string) {
		const link = `${window.location.origin}${resolve(`play/${code}`)}`;
		try {
			await navigator.clipboard.writeText(link);
			toasts.info('Join link copied.');
		} catch {
			toasts.error(`Could not copy automatically: ${link}`);
		}
	}

	function ask(c: Confirm) {
		confirm = c;
	}

	/** Read the action before closing: `{@const}` in the markup tracks `confirm` and turns null. */
	function acceptConfirm() {
		const run = confirm?.run;
		confirm = null;
		run?.();
	}

	function phaseText(r: RoomInfoResponse): string {
		const where =
			r.phase === 'lobby' ? 'waiting in the lobby' : r.phase === 'playing' ? 'game in progress' : 'game finished';
		return `${r.players_joined} of ${r.max_players} seats taken, ${r.difficulty}, ${where}`;
	}

	function onCodeInput(e: Event) {
		const el = e.currentTarget as HTMLInputElement;
		codeInput = normalizeRoomCode(el.value).slice(0, 4);
		el.value = codeInput;
	}
</script>

<svelte:head>
	<title>Play · Pandemic</title>
</svelte:head>

{#snippet signInLink()}
	{#if accounts.client}<a href={accounts.client.loginUrl()}>Sign in</a>{/if}
{/snippet}

{#if screen === 'entry'}
	<div class="entry">
		<section class="panel main-panel" aria-labelledby="entry-title">
			<header class="hd">
				<span class="badge"><Icon name="globe" size={22} /></span>
				<div>
					<p class="eyebrow">Online co-op</p>
					<h1 id="entry-title">Play online</h1>
				</div>
			</header>
			<p class="muted lead">
				Make a room and send the code to your team, or join one that already exists. A reload keeps your seat, and this device remembers it so you can rejoin
				from a new tab or a later visit.
			</p>
			{#if accounts.signedOut}
				<p class="muted" data-testid="signed-out">
					A name is all you need. {@render signInLink()} to keep your games in your history.
				</p>
			{/if}

			{#if accounts.client}
				{#if mine.length > 0}
					<ul class="mine" aria-label="Your rooms" data-testid="my-rooms">
						{#each mine as room (room.room_code)}
							<li>
								<span>
									Room <strong>{room.room_code}</strong>{room.rated ? ' (rated)' : ''}:
									{room.phase === 'lobby' ? 'waiting in the lobby' : 'game in progress'}
								</span>
								<button type="button" class="btn small" disabled={busy || !connectivity.online} onclick={() => resumeMine(room)}
									>{room.spectator ? 'Watch' : 'Resume'}</button
								>
							</li>
						{/each}
					</ul>
				{/if}
			{/if}

			{#if !connectivity.online}
				<p class="offline-note" role="status" data-testid="entry-offline">
					<Icon name="warn" size={16} />
					<span>You're offline. Online rooms need a connection. The local game works offline.</span>
				</p>
			{/if}

			{#if resumable}
				<div class="resume" role="status" data-testid="remembered-seat">
					<span>
						This device has your {resumable.role === 'spectator' ? 'spectator seat' : 'seat'} in room
						<strong>{resumable.code}</strong> as {resumable.name}.
						{#if resumable.account && accounts.signedOut}It is kept for your account. {@render signInLink()} to get back to it.{/if}
					</span>
					<span class="resume-actions">
						<button type="button" class="btn primary" disabled={busy || !connectivity.online} onclick={resume}
							>Rejoin as {resumable.name}</button
						>
						<button type="button" class="btn ghost" disabled={busy} onclick={forgetResumable}>Forget</button>
					</span>
				</div>
			{/if}
			{#if resumeError}<p class="bad" role="alert" data-testid="resume-error">{resumeError}</p>{/if}

			<form onsubmit={create}>
				<label class="field">
					Your name
					<input
						type="text"
						name="player-name"
						autocomplete="nickname"
						maxlength={MAX_NAME_LENGTH}
						bind:value={name}
					/>
				</label>
				{#if accounts.canRate}
					<label class="check">
						<input type="checkbox" bind:checked={rated} data-testid="rated-toggle" />
						Rated room: humans only, counts toward your team rating, no undo or reset. Adding a bot makes
						it casual.
					</label>
				{/if}
				<button type="submit" class="btn primary big" disabled={busy || !connectivity.online}>
					<Icon name="plus" size={18} /> Create a room
				</button>
			</form>

			<p class="or" aria-hidden="true"><span>or join with a code</span></p>

			<form
				onsubmit={(e) => {
					e.preventDefault();
					void join(false);
				}}
			>
				<label class="field">
					Room code
					<input
						type="text"
						class="code"
						name="room-code"
						autocomplete="off"
						autocapitalize="characters"
						spellcheck="false"
						maxlength="4"
						placeholder="ABCD"
						value={codeInput}
						oninput={onCodeInput}
					/>
				</label>
				{#if info}
					<p class="muted small" role="status">Room {info.room_code}: {phaseText(info)}.</p>
				{:else if infoError}
					<p class="small bad" role="status">{infoError}</p>
				{/if}
				<div class="row">
					<button type="submit" class="btn primary" disabled={busy || !connectivity.online || normalizedCode.length !== 4}>
						<Icon name="users" size={16} /> Join as a player
					</button>
					<button
						type="button"
						class="btn"
						disabled={busy || !connectivity.online || normalizedCode.length !== 4}
						onclick={() => join(true)}><Icon name="eye" size={16} /> Watch as a spectator</button
					>
				</div>
			</form>

			{#if formError}<p class="bad" role="alert">{formError}</p>{/if}
		</section>

		<section class="panel side-panel">
			<span class="badge alt"><Icon name="cards" size={20} /></span>
			<div class="txt">
				<h2>Same device instead?</h2>
				<p class="muted">
					Pass-and-play runs entirely in this browser, with no server and no room code.
				</p>
			</div>
			<button type="button" class="btn" onclick={startLocalMode}>Local pass-and-play</button>
		</section>
	</div>
{:else if screen === 'online' && online}
	{@const ctrl = online}
	{@const lobby = ctrl.lobby}
	{#snippet banner()}
		{#if ctrl.restarting && !ctrl.connected}
			<p class="banner" role="status" data-testid="restarting-banner">
				<Icon name="hourglass" size={16} /> The server is updating. Reconnecting; your game picks up where it was.
			</p>
		{:else if ctrl.status === 'connecting' && connectivity.online}
			<p class="banner" role="status"><Icon name="globe" size={16} /> Connecting to the room…</p>
		{:else if !ctrl.connected}
			<div class="banner warn" role="alert" data-testid="disconnected-banner">
				<Icon name="warn" size={16} />
				<span>
					<strong>Disconnected.</strong>
					{connectivity.online
						? 'Reconnecting to the room. What you see is the last known state.'
						: "You're offline. What you see is the last known state."}
				</span>
				<button type="button" class="btn small" onclick={() => ctrl.retryNow()}>Retry now</button>
			</div>
		{/if}
	{/snippet}

	{#if ctrl.ended}
		<section class="panel ended" role="alert">
			<span class="badge alt"><Icon name="warn" size={20} /></span>
			<h1>Connection lost</h1>
			<p>{ctrl.ended}</p>
			<button type="button" class="btn primary" onclick={() => back(false)}>Back to play</button>
		</section>
	{:else if ctrl.signIn}
		<section class="panel ended" role="alert" data-testid="seat-sign-in">
			<span class="badge alt"><Icon name="warn" size={20} /></span>
			<h1>Sign in to get back to your seat</h1>
			<p>Your seat in room {ctrl.code} is kept for your account. {@render signInLink()} to keep playing.</p>
			<button type="button" class="btn" onclick={() => back(false)}>Back to play</button>
		</section>
	{:else if ctrl.replaced}
		<section class="panel ended" role="alert" data-testid="seat-replaced">
			<span class="badge alt"><Icon name="warn" size={20} /></span>
			<h1>Open somewhere else</h1>
			<p>
				Your seat in room {ctrl.code} was opened in another tab or window, so this one stopped.
				Only one place can hold the seat at a time.
			</p>
			<div class="row">
				<button type="button" class="btn primary" disabled={!connectivity.online} onclick={() => ctrl.useHere()}
					>Use it here</button
				>
				<button type="button" class="btn" onclick={() => back(false)}>Back to play</button>
			</div>
		</section>
	{:else if !lobby}
		{@render banner()}
		<p class="muted center wait"><Icon name="hourglass" size={18} /> Joining room {ctrl.code}…</p>
		<p class="center"><button type="button" class="btn small ghost" onclick={() => back(false)}>Cancel</button></p>
	{:else if lobby.phase === 'lobby' || !ctrl.view || ctrl.cities.length === 0}
		{@render banner()}
		{#if lobby.phase === 'lobby'}
			<Lobby {ctrl} />
			<p class="center">
				<button
					type="button"
					class="btn ghost"
					onclick={() =>
						ask({
							title: 'Leave this room?',
							text: 'Your seat will be given up and the room code is needed to come back.',
							label: 'Leave room',
							run: back
						})}>Leave room</button
				>
			</p>
		{:else}
			<p class="muted center wait"><Icon name="hourglass" size={18} /> Loading the game…</p>
		{/if}
	{:else}
		{@const view = ctrl.view}
		{#snippet tools()}
			<span class="chip code-chip" title="Room code">Room <strong>{ctrl.code}</strong></span>
			{#if !ctrl.connected}
				<span class="chip warnchip">
					{ctrl.status === 'connecting' ? 'Connecting…' : 'Disconnected'}
				</span>
			{/if}
			<button type="button" class="btn small ghost" onclick={() => copyLink(ctrl.code)}>
				<Icon name="link" size={14} /> Copy link
			</button>
			{#if ctrl.isHost && view.outcome === null}
				{#each lobby.players.filter((p) => !p.connected && !p.bot) as p (p.slot)}
					<button
						type="button"
						class="btn small ghost"
						disabled={!ctrl.connected}
						title="A bot plays this seat until they reconnect"
						onclick={() => ctrl.handToBot(p.slot)}>Let a bot play for {p.name}</button
					>
				{/each}
				<button
					type="button"
					class="btn small ghost"
					disabled={!ctrl.connected}
					onclick={() =>
						ask({
							title: 'End the game?',
							text: 'Everyone returns to the lobby and this game is abandoned.',
							label: 'Return to lobby',
							run: () => ctrl.returnToLobby()
						})}>Back to lobby</button
				>
			{/if}
			<button
				type="button"
				class="btn small ghost"
				onclick={() =>
					ask({
						title: 'Leave this room?',
						text:
							ctrl.me.role === 'player'
								? 'You will not be able to take your seat back on this device.'
								: 'You can join again with the room code.',
						label: 'Leave room',
						run: back
					})}>Leave</button
			>
		{/snippet}
		{#snippet over()}
			{#if lobby.replay_ref && canWatchReplay(lobby, ctrl.session, ctrl.me.role)}
				{#key lobby.replay_ref}
					<ReviewPanel historyRef={lobby.replay_ref} />
				{/key}
				<a class="btn" href={resolve(`/replay?ref=${encodeURIComponent(lobby.replay_ref)}`)}>Watch the replay</a>
				{#if ctrl.session.account && ctrl.me.role === 'player'}
					<ShareReplay localRef={lobby.replay_ref} />
				{/if}
			{/if}
			{#if ctrl.isHost}
				<button type="button" class="btn primary" disabled={!ctrl.connected} onclick={() => ctrl.playAgain()}>Play again</button>
				<button type="button" class="btn" disabled={!ctrl.connected} onclick={() => ctrl.returnToLobby()}>Return to lobby</button>
			{:else}
				<span class="muted">Waiting for the host to start another game.</span>
			{/if}
		{/snippet}
		{@render banner()}
		<GameScreen
			{view}
			cities={ctrl.cities}
			names={ctrl.names}
			bots={ctrl.seatBots}
			batches={ctrl.batches}
			lastEvents={ctrl.lastEvents}
			onaction={(a) => ctrl.submit(a)}
			toolbar={tools}
			gameOver={over}
			stale={!ctrl.connected}
		/>
	{/if}
{:else if screen === 'local' && local}
	{@const ctrl = local}
	{#if ctrl.phase === 'loading'}
		<p class="muted center wait"><Icon name="hourglass" size={18} /> Loading the rules engine…</p>
	{:else if ctrl.phase === 'failed'}
		<section class="panel ended" role="alert">
			<span class="badge alt"><Icon name="warn" size={20} /></span>
			<h1>Could not start</h1>
			<p>The rules engine failed to load: {ctrl.failure}</p>
			<button type="button" class="btn primary" onclick={leaveLocal}>Back</button>
		</section>
	{:else if ctrl.phase === 'setup'}
		{#if ctrl.notice}
			<p class="notice" role="status" data-testid="old-save-notice">{ctrl.notice}</p>
		{/if}
		<LocalSetup initial={loadLocalSetup()} onstart={startLocalGame} />
		<p class="center"><button type="button" class="btn ghost" onclick={leaveLocal}>Back</button></p>
	{:else if ctrl.view}
		{@const view = ctrl.view}
		{#snippet tools()}
			{#if view.outcome === null}
				<label class="seat">
					<span>Viewing as</span>
					<select
						value={ctrl.viewSeat ?? 0}
						onchange={(e) => ctrl.switchSeat(Number(e.currentTarget.value))}
					>
						{#each view.players as p, i (i)}
							<option value={i} disabled={ctrl.bots[i] !== null}
								>{seatName(ctrl.names, i)} ({roleName(p.role)}){ctrl.bots[i] ? ' · Bot' : ''}</option
							>
						{/each}
					</select>
				</label>
				{#if ctrl.thinking !== null}
					<span class="muted thinking" role="status" data-testid="bot-thinking"
						><Icon name="hourglass" size={14} /> {seatName(ctrl.names, ctrl.thinking)} is thinking…</span
					>
				{/if}
			{/if}
			<button type="button" class="btn small ghost" onclick={() => openLocalReplay(ctrl)}>Replay</button>
			<button
				type="button"
				class="btn small ghost"
				onclick={() =>
					ask({
						title: 'Quit this game?',
						text: 'The game in progress is discarded.',
						label: 'Quit game',
						run: () => ctrl.quit()
					})}>Quit</button
			>
		{/snippet}
		{#snippet over()}
			<button type="button" class="btn primary" onclick={() => ctrl.newGame()}>New game, same settings</button>
			<button type="button" class="btn" onclick={() => openLocalReplay(ctrl)}>Watch the replay</button>
			<button type="button" class="btn" onclick={() => ctrl.quit()}>Change settings</button>
			{#key ctrl.clientGameId}
				<ReviewPanel source={() => ctrl.replayBundle()} historyRef={savedReplays[ctrl.clientGameId]?.split(/\//).at(-1)} />
			{/key}
			{#if savedReplays[ctrl.clientGameId]}
				<a class="muted saved" href={savedReplays[ctrl.clientGameId]} data-testid="saved-to-history"
					>Saved to your history</a
				>
			{/if}
		{/snippet}
		<GameScreen
			{view}
			cities={ctrl.cities}
			names={ctrl.names}
			bots={ctrl.seatBots}
			batches={ctrl.batches}
			lastEvents={ctrl.lastEvents}
			onaction={(a) => ctrl.submit(a)}
			toolbar={tools}
			gameOver={over}
		/>
	{/if}
{/if}

{#if confirm}
	{@const c = confirm}
	<Modal title={c.title} onclose={() => (confirm = null)}>
		<p>{c.text}</p>
		{#snippet actions()}
			<button type="button" class="btn" onclick={() => (confirm = null)}>Stay</button>
			<button
				type="button"
				class="btn danger"
				onclick={acceptConfirm}>{c.label}</button
			>
		{/snippet}
	</Modal>
{/if}

<style>
	.entry {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: 1rem;
		max-width: 34rem;
		margin: 1rem auto;
	}

	.main-panel {
		padding: 1.5rem 1.4rem 1.6rem;
		border-radius: var(--radius-lg);
	}

	.hd {
		display: flex;
		align-items: center;
		gap: 0.9rem;
		margin-bottom: 0.7rem;
	}

	.badge {
		flex: none;
		display: inline-grid;
		place-items: center;
		width: 3rem;
		height: 3rem;
		border-radius: 14px;
		background: color-mix(in srgb, var(--accent) 16%, var(--panel-2));
		color: var(--accent-text);
		box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--accent) 34%, transparent);
	}

	.badge.alt {
		width: 2.6rem;
		height: 2.6rem;
		border-radius: 12px;
		background: var(--panel-2);
		box-shadow: inset 0 0 0 1px var(--border-strong);
		color: var(--muted);
	}

	.eyebrow {
		margin: 0 0 0.1rem;
		font-size: 0.74rem;
		font-weight: 800;
		letter-spacing: 0.18em;
		text-transform: uppercase;
		color: var(--accent-text);
	}

	h1 {
		font-size: 2rem;
		margin: 0;
	}

	h2 {
		margin: 0 0 0.3rem;
	}

	.lead {
		margin: 0 0 0.5rem;
		line-height: 1.5;
	}

	form {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: 0.7rem;
		margin-top: 0.8rem;
	}

	.or {
		display: flex;
		align-items: center;
		gap: 0.8rem;
		margin: 1.3rem 0 0;
		font-size: 0.78rem;
		font-weight: 700;
		letter-spacing: 0.12em;
		text-transform: uppercase;
		color: var(--muted);
	}

	.or::before,
	.or::after {
		content: '';
		flex: 1;
		height: 1px;
		background: linear-gradient(90deg, transparent, var(--border-strong), transparent);
	}

	.code {
		font-family: var(--mono);
		font-size: 1.9rem;
		font-weight: 800;
		letter-spacing: 0.4em;
		padding-left: 0.9rem;
		text-transform: uppercase;
		text-align: center;
		color: var(--accent-text);
	}

	.code::placeholder {
		color: var(--muted);
		opacity: 0.5;
	}

	.row {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
	}

	.row .btn {
		flex: 1 1 11rem;
	}

	.small {
		font-size: 0.88rem;
		margin: 0;
	}

	.bad {
		color: var(--bad);
		margin: 0;
	}

	.resume {
		display: flex;
		flex-wrap: wrap;
		gap: 0.6rem;
		align-items: center;
		justify-content: space-between;
		padding: 0.6rem 0.8rem;
		border: 1px dashed var(--accent);
		border-radius: var(--radius);
		background: color-mix(in srgb, var(--accent) 8%, transparent);
		margin-top: 0.6rem;
	}

	.resume-actions {
		display: flex;
		flex-wrap: wrap;
		gap: 0.4rem;
	}

	.mine {
		list-style: none;
		padding: 0;
		margin: 0.6rem 0 0;
		display: grid;
		gap: 0.4rem;
	}

	.mine li {
		display: flex;
		flex-wrap: wrap;
		gap: 0.6rem;
		align-items: center;
		justify-content: space-between;
	}

	.check {
		display: flex;
		gap: 0.5rem;
		align-items: center;
		margin-bottom: 0.6rem;
	}

	.side-panel {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.9rem;
	}

	.side-panel .txt {
		flex: 1 1 14rem;
		min-width: 0;
	}

	.side-panel p {
		margin: 0;
		font-size: 0.92rem;
	}

	.notice {
		margin: 0 auto 0.8rem;
		max-width: 40rem;
		padding: 0.6rem 0.9rem;
		border-radius: var(--radius-sm);
		border: 1px solid color-mix(in srgb, var(--warn) 45%, var(--border));
		background: color-mix(in srgb, var(--warn) 12%, var(--bg-elev));
		font-weight: 600;
	}

	.center {
		text-align: center;
	}

	.wait {
		display: flex;
		align-items: center;
		justify-content: center;
		gap: 0.5rem;
		margin: 2rem 0;
	}

	.ended {
		max-width: 32rem;
		margin: 2rem auto;
		display: grid;
		gap: 0.6rem;
		justify-items: start;
	}

	.ended h1 {
		font-size: 1.6rem;
	}

	.ended p {
		margin: 0;
	}

	.banner {
		display: flex;
		align-items: center;
		justify-content: center;
		gap: 0.5rem;
		margin: 0 0 0.6rem;
		padding: 0.45rem 0.8rem;
		border-radius: var(--radius);
		background: var(--panel-2);
		border: 1px solid var(--border);
		text-align: center;
	}

	.banner.warn {
		border-color: var(--warn);
		color: var(--fg-strong);
		background: color-mix(in srgb, var(--warn) 16%, var(--panel-2));
		flex-wrap: wrap;
	}

	.banner.warn :global(svg) {
		color: var(--warn);
	}

	.offline-note {
		display: flex;
		gap: 0.5rem;
		align-items: flex-start;
		margin: 0.6rem 0 0;
		padding: 0.55rem 0.75rem;
		border-radius: var(--radius);
		border: 1px solid var(--warn);
		background: color-mix(in srgb, var(--warn) 14%, transparent);
		font-size: 0.92rem;
		line-height: 1.4;
	}

	.warnchip {
		color: var(--warn);
		border-color: var(--warn);
	}

	.code-chip strong {
		font-family: var(--mono);
		letter-spacing: 0.15em;
		color: var(--accent-text);
	}

	.thinking {
		display: inline-flex;
		align-items: center;
		gap: 0.3rem;
		font-size: 0.85rem;
	}

	.seat {
		flex: 1 1 14rem;
		min-width: 0;
		max-width: 100%;
		display: inline-flex;
		align-items: center;
		gap: 0.4rem;
		font-size: 0.9rem;
	}

	.seat select {
		flex: 1;
		min-width: 0;
		min-height: 2rem;
	}

	@media (pointer: coarse) {
		.seat select {
			min-height: 2.75rem;
		}
	}
</style>
