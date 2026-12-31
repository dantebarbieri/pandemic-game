<script lang="ts">
	import { resolve } from '$app/paths';
	import { onMount } from 'svelte';
	import GameScreen from '#lib/components/GameScreen.svelte';
	import Lobby from '#lib/components/Lobby.svelte';
	import LocalSetup from '#lib/components/LocalSetup.svelte';
	import { LAB_LOBBY, LAB_LOBBY_SESSION } from '#lib/lab/fixtures.ts';
	import { buildScene, type SceneName } from '#lib/lab/scenes.ts';
	import { ScriptedController } from '#lib/lab/scripted-controller.svelte.ts';
	import { OnlineController } from '#lib/play/online-controller.svelte.ts';
	import { DEFAULT_LOCAL_SETUP } from '#lib/play/session.ts';
	import type { MapCity } from '#lib/play/types.ts';
	import { loadMap, loadWasm } from '#lib/wasm.ts';

	interface Props {
		name: SceneName;
		/** Start from the "before" state and deliver the scene's events after mounting. */
		autoplay: boolean;
		/** Hide the lab's own controls so screenshots show only the game. */
		clean: boolean;
	}

	let { name, autoplay, clean }: Props = $props();

	type Kind = 'loading' | 'lobby' | 'local-setup' | 'game' | 'error';

	const ctrl = new ScriptedController();
	let kind = $state<Kind>('loading');
	let cities = $state.raw<MapCity[]>([]);
	let online = $state.raw<OnlineController | null>(null);
	let error = $state<string | null>(null);

	async function init() {
		try {
			if (name === 'lobby') {
				const room = new OnlineController(LAB_LOBBY_SESSION);
				room.lobby = LAB_LOBBY;
				room.status = 'open';
				online = room;
				kind = 'lobby';
			} else if (name === 'local-setup') {
				kind = 'local-setup';
			} else {
				const wasm = await loadWasm();
				cities = loadMap(wasm);
				const scene = buildScene(name, wasm);
				if (scene.kind !== 'game') throw new Error(`scene ${name} is not a game scene`);
				ctrl.load(scene, autoplay);
				kind = 'game';
			}
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
			console.error('[lab] could not build the scene:', e);
			kind = 'error';
		}
	}

	onMount(() => {
		void init();
		const lab = {
			scene: name,
			replay: () => ctrl.replay(),
			play: () => ctrl.play(),
			reset: () => ctrl.reset(),
			phase: () => ctrl.phase,
			plays: () => ctrl.plays
		};
		(window as unknown as { __lab?: typeof lab }).__lab = lab;
		return () => {
			delete (window as unknown as { __lab?: typeof lab }).__lab;
			ctrl.dispose();
		};
	});
</script>

<div
	class="lab-root"
	data-lab-scene={name}
	data-lab-kind={kind}
	data-lab-ready={kind !== 'loading'}
	data-lab-phase={kind === 'game' ? ctrl.phase : 'static'}
	data-lab-plays={ctrl.plays}
>
	{#if kind === 'error'}
		<p class="panel bad" role="alert">The lab could not build “{name}”: {error}</p>
	{:else if kind === 'lobby' && online}
		<Lobby ctrl={online} />
		<p class="center">
			<button type="button" class="btn ghost">Leave room</button>
		</p>
	{:else if kind === 'local-setup'}
		<LocalSetup initial={DEFAULT_LOCAL_SETUP} onstart={() => {}} />
		<p class="center"><button type="button" class="btn ghost">Back</button></p>
	{:else if kind === 'game' && ctrl.view}
		{#snippet tools()}
			{#if !clean}
				<span class="chip" title="Lab scene">Lab: {name}</span>
				{#if ctrl.hasEvents}
					<button type="button" class="btn small" aria-label="Replay scene" onclick={() => ctrl.replay()}
						>Replay</button
					>
				{/if}
				<a class="btn small ghost" href={resolve('/lab')}>All scenes</a>
			{/if}
		{/snippet}
		{#snippet over()}
			<button type="button" class="btn primary" onclick={() => ctrl.replay()}>New game, same settings</button>
			<a class="btn" href={resolve('/lab')}>Change settings</a>
		{/snippet}
		<GameScreen
			view={ctrl.view}
			{cities}
			names={ctrl.names}
			batches={ctrl.batches}
			lastEvents={ctrl.lastEvents}
			onaction={(a) => ctrl.submit(a)}
			toolbar={tools}
			gameOver={over}
		/>
	{:else}
		<p class="muted center">Building the scene…</p>
	{/if}
</div>

<style>
	/* Lay the lab out like /play, which gets the wide layout from the root layout. */
	:global(main#main:has(> .lab-root)) {
		max-width: none;
		padding: 0.6rem 0.6rem 1rem;
	}

	:global(.app:has(.lab-root) > footer) {
		display: none;
	}

	.center {
		text-align: center;
	}

	.bad {
		color: var(--bad);
	}
</style>
