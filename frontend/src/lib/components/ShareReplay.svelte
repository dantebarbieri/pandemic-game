<script lang="ts">
	// "Share replay": turns a finished online game into a link anyone can open. Renders nothing for
	// people who cannot share it. The rules are in docs/replay-links.md of game-accounts.
	import { replayLink, type ReplayLink } from '@danteb/accounts-client/replay-share';
	import { openShareDialog } from '@danteb/accounts-client/share-dialog';
	import Icon from '#lib/components/ui/Icon.svelte';
	import { accounts } from '#lib/play/accounts.svelte.ts';

	interface Props {
		/** The server's reference to the finished game. */
		localRef: string;
		small?: boolean;
	}

	let { localRef, small = false }: Props = $props();

	/** How long to wait before asking again whether the game can be shared. */
	const RETRY_MS = 10_000;

	const game = 'pandemic';
	/** `null` while not shared; `undefined` when it cannot be, or before the server has said. */
	let link = $state<ReplayLink | undefined>();
	let open = $state(false);
	let tries = $state(0);
	const accountId = $derived(accounts.account?.id);

	async function token(force?: boolean): Promise<string> {
		if (!accounts.client) throw new Error('Your account could not be reached. Try again in a moment.');
		return accounts.client.getToken('game', force);
	}

	$effect(() => {
		void tries;
		const ref = localRef;
		if (!accountId) {
			link = undefined;
			return;
		}
		let current = true;
		let timer: ReturnType<typeof setTimeout> | undefined;
		token()
			.then((token) => replayLink({ game, localRef: ref, token }))
			.then(
				(found) => {
					if (current) link = found;
				},
				// Without an answer there is no telling whether the button would work.
				() => {
					if (current) timer = setTimeout(() => tries++, RETRY_MS);
				}
			);
		return () => {
			current = false;
			clearTimeout(timer);
		};
	});

	async function share(e: MouseEvent) {
		open = true;
		await openShareDialog({
			game,
			localRef,
			title: 'Pandemic replay',
			opener: e.currentTarget as HTMLElement,
			getToken: token,
			guest: accounts.account?.kind === 'guest',
			link,
			onChange: (now) => (link = now)
		});
		open = false;
	}
</script>

<!-- The button stays while its dialog is open: that says itself why sharing stopped working. -->
{#if link !== undefined || open}
	<button type="button" class="btn" class:small class:ghost={small} onclick={share}>
		<Icon name="link" size={small ? 14 : 16} /> Share replay
	</button>
{/if}
