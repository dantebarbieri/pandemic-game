<script lang="ts" module>
	/** Closes the bubble that is open now; only one shows at a time. */
	let closeOpen: (() => void) | null = null;
</script>

<script lang="ts">
	import { onMount } from 'svelte';
	import { botInfo, loadBotInfo, type SeatBot } from '#lib/play/bot-info.svelte.ts';

	interface Props {
		name: string;
		bot: SeatBot;
		/** Only the word, for use inside a control such as a seat to choose. */
		plain?: boolean;
	}

	let { name, bot, plain = false }: Props = $props();

	const EDGE = 8;
	const GAP = 6;
	/** Time to move the mouse from the badge onto the bubble. */
	const LEAVE_MS = 150;

	const id = $props.id();
	const info = $derived(bot.strategy ? botInfo(bot.strategy) : null);
	const label = $derived(
		(bot.standIn ? `${name} is away, a bot is playing` : `${name} is a bot`) + (info ? `: ${info.label}` : '')
	);

	let root = $state<HTMLElement>();
	let button = $state<HTMLButtonElement>();
	let bubble = $state<HTMLElement>();
	let open = $state(false);
	/** Opened by a click, tap or key, so it stays when the mouse leaves. */
	let pinned = false;
	/** Closed under the mouse: it has to leave and come back to open it again. */
	let dismissed = false;
	let leaving: ReturnType<typeof setTimeout> | undefined;
	let anchor = { x: 0, y: 0 };

	onMount(() => {
		void loadBotInfo();
		return close;
	});

	function show(pin: boolean) {
		if (closeOpen !== close) closeOpen?.();
		closeOpen = close;
		pinned = pin;
		open = true;
	}

	function close() {
		clearTimeout(leaving);
		dismissed = open;
		open = false;
		if (closeOpen === close) closeOpen = null;
	}

	function onclick() {
		// The mouse opened it on its way here: the first click keeps it, the next one closes it.
		if (open && pinned) close();
		else show(true);
	}

	function onpointerenter(e: PointerEvent) {
		dismissed = false;
		if (e.pointerType === 'mouse') clearTimeout(leaving);
	}

	// Not on enter, which also fires when the page changes under a mouse that is not in use.
	function onpointermove(e: PointerEvent) {
		if (e.pointerType === 'mouse' && !open && !dismissed) show(false);
	}

	function onpointerleave(e: PointerEvent) {
		if (e.pointerType === 'mouse' && open && !pinned) leaving = setTimeout(close, LEAVE_MS);
	}

	function place() {
		if (!button || !bubble) return;
		const at = button.getBoundingClientRect();
		const box = bubble.getBoundingClientRect();
		const { clientWidth, clientHeight } = document.documentElement;
		const below = at.bottom + GAP;
		const top = below + box.height + EDGE <= clientHeight ? below : at.top - GAP - box.height;
		bubble.style.left = `${Math.max(EDGE, Math.min(at.left, clientWidth - box.width - EDGE))}px`;
		bubble.style.top = `${Math.max(EDGE, Math.min(top, clientHeight - box.height - EDGE))}px`;
		anchor = { x: at.left, y: at.top };
	}

	$effect(() => {
		if (!open || !bubble) return;
		// The top layer: above every card and dialog, and never clipped by a scrolling panel.
		bubble.showPopover?.();
		const resized = new ResizeObserver(place);
		resized.observe(bubble);
		resized.observe(document.body);
		place();

		const outside = (e: Event) => {
			if (!root?.contains(e.target as Node)) close();
		};
		const onkey = (e: KeyboardEvent) => {
			if (e.key !== 'Escape') return;
			e.stopPropagation();
			close();
		};
		const onscroll = () => {
			const at = button?.getBoundingClientRect();
			if (!at || Math.abs(at.left - anchor.x) > EDGE || Math.abs(at.top - anchor.y) > EDGE) close();
		};
		document.addEventListener('pointerdown', outside, true);
		window.addEventListener('keydown', onkey, true);
		window.addEventListener('scroll', onscroll, { capture: true, passive: true });
		window.addEventListener('resize', place);
		return () => {
			resized.disconnect();
			document.removeEventListener('pointerdown', outside, true);
			window.removeEventListener('keydown', onkey, true);
			window.removeEventListener('scroll', onscroll, true);
			window.removeEventListener('resize', place);
		};
	});
</script>

{#if plain}
	<span class="pill">Bot</span>
{:else}
	<span class="bot-badge" bind:this={root} {onpointerenter} {onpointermove} {onpointerleave} role="presentation">
		<button
			type="button"
			bind:this={button}
			aria-label={label}
			aria-expanded={open}
			aria-controls={open ? id : undefined}
			aria-describedby={open ? id : undefined}
			data-testid="bot-badge"
			{onclick}
			onblur={close}
		>
			<span class="pill">Bot</span>
		</button>
		{#if open}
			<span class="bubble" {id} popover="manual" bind:this={bubble} data-testid="bot-bubble">
				<strong>{info?.title ?? 'Bot'}</strong>
				{#if bot.standIn}<span>Playing for {name} while they are away.</span>{/if}
				{#if info?.how}<span>{info.how}</span>{/if}
			</span>
		{/if}
	</span>
{/if}

<style>
	.bot-badge {
		display: inline-flex;
		flex: none;
		vertical-align: middle;
	}

	button {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		position: relative;
		z-index: 1;
		padding: 0;
		border: 0;
		background: none;
		cursor: pointer;
	}

	button:focus-visible {
		outline: none;
	}

	button:focus-visible .pill {
		outline: 2px solid var(--focus);
		outline-offset: 2px;
	}

	.pill {
		display: inline-block;
		flex: none;
		height: 1.25rem;
		padding: 0 0.5rem;
		border: 1px solid var(--border-strong);
		border-radius: 999px;
		background: var(--panel-2);
		color: var(--fg);
		font-family: var(--font);
		font-size: 0.75rem;
		font-weight: 700;
		line-height: calc(1.25rem - 2px);
		letter-spacing: 0;
		text-transform: none;
		white-space: nowrap;
	}

	button:hover .pill,
	button[aria-expanded='true'] .pill {
		border-color: var(--accent);
	}

	/* A finger-sized target that takes no more room than the pill. `--hit-shift` moves the target
	   up, not the pill, away from a control right below. */
	@media (any-pointer: coarse) {
		button {
			--hit: 2.75rem;
			width: var(--hit);
			height: var(--hit);
			margin: calc((1.25rem - var(--hit)) / 2 - var(--hit-shift, 0px)) -0.2rem
				calc((1.25rem - var(--hit)) / 2 + var(--hit-shift, 0px));
		}

		.pill {
			translate: 0 var(--hit-shift, 0px);
		}
	}

	.bubble {
		position: fixed;
		inset: auto;
		z-index: 60;
		display: grid;
		gap: 0.2rem;
		width: max-content;
		max-width: min(17rem, calc(100vw - 1rem));
		max-height: calc(100dvh - 1rem);
		margin: 0;
		padding: 0.55rem 0.75rem;
		overflow: auto;
		border: 1px solid var(--border-strong);
		border-radius: 8px;
		background: var(--tip-bg);
		color: var(--tip-fg);
		box-shadow: var(--shadow-md);
		font-family: var(--font);
		font-size: 0.84rem;
		font-weight: 500;
		line-height: 1.4;
		letter-spacing: 0;
		text-align: left;
		text-transform: none;
		white-space: normal;
		overflow-wrap: anywhere;
		animation: fade-in 0.15s ease-out;
	}

	.bubble strong {
		font-size: 0.92rem;
	}
</style>
