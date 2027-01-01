<script lang="ts">
	import { page } from '$app/state';
	import SharedReplayApp from '#lib/components/SharedReplayApp.svelte';
</script>

{#key page.params.token}
	<SharedReplayApp token={page.params.token ?? ''} />
{/key}
