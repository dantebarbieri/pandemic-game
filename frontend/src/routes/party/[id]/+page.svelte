<script lang="ts">
	import { page } from '$app/state';
	import PartyApp from '#lib/components/PartyApp.svelte';
</script>

{#key page.params.id}
	<PartyApp party={page.params.id ?? ''} />
{/key}
