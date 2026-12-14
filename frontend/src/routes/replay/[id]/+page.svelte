<script lang="ts">
	import { page } from '$app/state';
	import ReplayView from '#lib/replay/ReplayView.svelte';
</script>

{#key page.params.id}
	<ReplayView id={page.params.id} />
{/key}
