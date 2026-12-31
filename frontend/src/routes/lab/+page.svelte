<script lang="ts">
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { EVENT_SCENES, SCENE_INFO, SCENE_NAMES, isSceneName } from '#lib/lab/scenes.ts';
	import LabStage from './LabStage.svelte';

	const scene = $derived(page.url.searchParams.get('scene'));
	const autoplay = $derived(page.url.searchParams.get('autoplay') === '1');
	const clean = $derived(page.url.searchParams.get('clean') === '1');
</script>

<svelte:head>
	<meta name="robots" content="noindex,nofollow" />
	<title>Lab · Pandemic</title>
</svelte:head>

{#if isSceneName(scene)}
	{#key `${scene}|${autoplay}|${clean}`}
		<LabStage name={scene} {autoplay} {clean} />
	{/key}
{:else}
	<section class="panel picker" aria-labelledby="lab-title">
		<h1 id="lab-title">Visual lab</h1>
		<p class="muted">
			Reproducible game states for screenshots and tests. Add <code>&amp;autoplay=1</code> to an event scene to
			watch its animation play, and <code>&amp;clean=1</code> to hide the lab controls.
		</p>
		{#if scene}<p class="bad" role="alert">Unknown scene “{scene}”.</p>{/if}
		<ul>
			{#each SCENE_NAMES as name (name)}
				<li>
					<a href={resolve(`/lab?scene=${name}`)}>{SCENE_INFO[name].title}</a>
					{#if EVENT_SCENES.includes(name)}
						(<a href={resolve(`/lab?scene=${name}&autoplay=1`)}>autoplay</a>)
					{/if}
					<span class="muted">{SCENE_INFO[name].description}</span>
				</li>
			{/each}
		</ul>
	</section>
{/if}

<style>
	.picker {
		max-width: 46rem;
		margin: 1rem auto;
	}

	ul {
		padding-left: 1.2rem;
		display: grid;
		gap: 0.4rem;
	}

	.bad {
		color: var(--bad);
	}
</style>
