<script lang="ts">
	// The shared <accounts-header> widget: profile, guest or saved status, Save account / Sign in,
	// Sign out and account settings. Shown only when the server uses shared accounts.
	import { onMount } from 'svelte';
	import type { AccountsClient } from '@danteb/accounts-client';
	import { registerAccountHeader, type AccountHeaderElement } from '@danteb/accounts-client/header';
	import { accounts } from '#lib/play/accounts.svelte.ts';

	onMount(() => {
		registerAccountHeader();
		void accounts.init();
	});

	function attach(el: HTMLElement, client: AccountsClient) {
		const header = el as AccountHeaderElement;
		header.client = client;
		return {
			update(next: AccountsClient) {
				header.client = next;
			},
			destroy() {
				header.client = null;
			}
		};
	}
</script>

{#if accounts.client}
	<div class="account" data-testid="account">
		<accounts-header use:attach={accounts.client}></accounts-header>
	</div>
{/if}

<style>
	.account {
		min-width: 0;
		max-width: 100%;
	}

	/* The widget follows the OS colour scheme by default; follow the site's theme toggle instead. */
	accounts-header {
		display: block;
		max-width: 100%;
		color: var(--fg);
		font-family: inherit;
		--account-header-surface: color-mix(in srgb, var(--fg) 6%, transparent);
		--account-header-accent: var(--accent-text);
	}
</style>
