<script lang="ts">
	import { page } from '$app/state';
	import RoomLinkApp from '#lib/components/RoomLinkApp.svelte';
	import { normalizeRoomCode } from '#lib/play/rest-client.ts';

	// Turn alerts and the accounts site link to games in progress as `/rooms/<code>`.
	const code = $derived(normalizeRoomCode(page.params.code ?? ''));
</script>

{#key code}
	<RoomLinkApp {code} />
{/key}
