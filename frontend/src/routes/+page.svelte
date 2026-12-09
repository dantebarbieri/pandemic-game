<script lang="ts">
</script>

<svelte:head>
	<title>Pandemic: cooperative board game online</title>
</svelte:head>

<section class="hero">
	<h1>Pandemic</h1>
	<p class="lead">
		Work together as a team of specialists to cure four diseases before they overrun the world.
		Play online with friends in a shared room, or pass one device around the table.
	</p>
	<div class="cta">
		<a class="btn primary big" href="/play">Play online</a>
		<a class="btn big" href="/play?mode=local">Local pass-and-play</a>
		<a class="btn big ghost" href="/rules">Rules</a>
	</div>
</section>

<section class="cards">
	<article class="panel">
		<h2>Online rooms</h2>
		<p>
			Create a room, share the four-letter code or link, and start once everybody is seated. Two
			to six players, with a spectator seat for anyone watching.
		</p>
	</article>
	<article class="panel">
		<h2>Pass-and-play</h2>
		<p>
			No server needed: the rules engine runs in your browser. Hands can stay private, with a hand-over
			screen between turns.
		</p>
	</article>
	<article class="panel">
		<h2>Clear at a glance</h2>
		<p>
			Every disease has its own colour, letter and shape, and every action is a button, so the
			game is usable by keyboard and on a phone.
		</p>
	</article>
</section>

<style>
	.hero {
		text-align: center;
		padding: 2.5rem 0 1.5rem;
	}

	h1 {
		font-size: clamp(2.4rem, 8vw, 4rem);
		letter-spacing: 0.04em;
		margin-bottom: 0.3em;
	}

	.lead {
		max-width: 38rem;
		margin: 0 auto 1.6rem;
		font-size: 1.15rem;
		color: var(--muted);
	}

	.cta {
		display: flex;
		flex-wrap: wrap;
		gap: 0.8rem;
		justify-content: center;
	}

	.cards {
		display: grid;
		gap: 1rem;
		grid-template-columns: repeat(auto-fit, minmax(15rem, 1fr));
		margin-top: 1.5rem;
	}

	.cards p {
		margin: 0;
		color: var(--muted);
	}
</style>
