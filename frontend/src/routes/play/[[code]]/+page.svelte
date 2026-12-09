<script lang="ts">
	import { page } from '$app/state';
	import PlayApp from '#lib/components/PlayApp.svelte';

	// Read once: the app rewrites the URL itself after creating or joining a room.
	const code = page.params.code ?? page.url.searchParams.get('room');
	const mode = page.url.searchParams.get('mode');
</script>

<PlayApp {code} {mode} />
