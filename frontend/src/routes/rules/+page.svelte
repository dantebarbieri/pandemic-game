<script lang="ts">
	import { DISEASES, EVENT_INFO, ROLE_INFO } from '#lib/game/info.ts';
	import { COLORS, EVENT_KINDS, ROLES } from '#lib/play/types.ts';
</script>

<svelte:head>
	<title>Rules · Pandemic</title>
</svelte:head>

<article class="rules">
	<h1>How to play</h1>
	<p class="lead">
		A short guide to this online version. It is written for this implementation and is not the
		official rulebook.
	</p>

	<nav class="toc panel" aria-label="On this page">
		<a href="#goal">Goal</a>
		<a href="#turn">Your turn</a>
		<a href="#actions">Actions</a>
		<a href="#roles">Roles</a>
		<a href="#events">Event cards</a>
		<a href="#lose">Losing</a>
		<a href="#players">Player count</a>
		<a href="#online">Online notes</a>
	</nav>

	<section id="goal">
		<h2>Goal</h2>
		<p>
			The team wins together by discovering a cure for all four diseases: <span class="dis">
				{#each COLORS as c (c)}
					<span class="tag" style:--c={DISEASES[c].cssVar} style:--ink={DISEASES[c].ink}
						>{DISEASES[c].letter} {DISEASES[c].name}</span
					>
				{/each}
			</span>
			The win is immediate, even in the middle of a turn. Everyone loses together if a loss condition
			is reached first.
		</p>
		<p>
			Every disease has a colour, a letter and a shape on the map and in your hand, so the game
			can be read without relying on colour alone.
		</p>
	</section>

	<section id="turn">
		<h2>Your turn</h2>
		<ol>
			<li>Take up to <strong>four actions</strong>. You may stop early with <em>End actions</em>.</li>
			<li>Draw <strong>two cards</strong> from the player deck. Epidemic cards are resolved at once.</li>
			<li>If you hold more than <strong>seven cards</strong>, discard down to seven. Event cards may be played instead of discarding.</li>
			<li>
				Infect cities: reveal as many infection cards as the current <strong>infection rate</strong>
				and add one cube of the city&rsquo;s colour to each.
			</li>
		</ol>
		<p>
			A city never holds more than three cubes of a colour. Adding a fourth causes an
			<strong>outbreak</strong>: every connected city receives one cube of that colour instead. If that
			fills another city, the outbreak chains, but a city breaks out only once per chain. Each outbreak
			moves the outbreak track one step.
		</p>
		<h3>Epidemics</h3>
		<p>
			When you draw an epidemic card: the infection rate steps up, the bottom infection card is
			revealed and its city receives three cubes, and then the infection discard pile is shuffled and
			put back on top of the infection deck. The deck contains four, five or six epidemics depending
			on the difficulty: Introductory, Standard or Heroic.
		</p>
	</section>

	<section id="actions">
		<h2>Actions</h2>
		<ul>
			<li><strong>Drive or ferry</strong> to a connected city (the lines on the map).</li>
			<li><strong>Direct flight:</strong> discard the card of the city you want to reach.</li>
			<li><strong>Charter flight:</strong> discard the card of the city you are in to reach any city.</li>
			<li><strong>Shuttle:</strong> from one research station to any other.</li>
			<li><strong>Build a station</strong> in your city by discarding its card. Only six stations can exist; building a seventh means picking one to take down.</li>
			<li><strong>Treat</strong> one cube of a colour in your city. Once a disease is cured, a single action clears every cube of that colour from the city.</li>
			<li><strong>Share knowledge</strong> with another player in the same city: hand over the card of that city (the Researcher may give any city card). Both players must agree.</li>
			<li><strong>Discover a cure</strong> at a station by discarding five cards of one colour (four for the Scientist).</li>
		</ul>
		<p>
			A cured disease with no cubes left on the board is <strong>eradicated</strong>. It can never
			spread again.
		</p>
	</section>

	<section id="roles">
		<h2>Roles</h2>
		<p>Each player receives a different role at the start. Each one bends one rule in the team&rsquo;s favour.</p>
		<dl class="roles">
			{#each ROLES as r (r)}
				<div>
					<dt>
						<span class="swatch" style:background={ROLE_INFO[r].fill}></span>
						{ROLE_INFO[r].name}
					</dt>
					<dd>{ROLE_INFO[r].ability}</dd>
				</div>
			{/each}
		</dl>
	</section>

	<section id="events">
		<h2>Event cards</h2>
		<p>
			Event cards sit in your hand but are not tied to your city and cost no action. You may play one
			whenever the game is waiting for input, even outside your own turn. A played event goes to the
			player discard pile; an event stored by the Contingency Planner leaves the game instead.
		</p>
		<dl class="roles">
			{#each EVENT_KINDS as e (e)}
				<div>
					<dt>{EVENT_INFO[e].name}</dt>
					<dd>
						{#if e === 'Forecast'}
							Look at the top six cards of the infection deck, then put them back in any order you
							like.
						{:else if e === 'GovernmentGrant'}
							Build a research station in any city that lacks one, without discarding a city card. If
							six stations already exist, you also choose which one to remove.
						{:else if e === 'Airlift'}
							Move any one pawn to any city. Moving another player&rsquo;s pawn needs their
							consent.
						{:else if e === 'OneQuietNight'}
							The next infection step is skipped entirely.
						{:else}
							Take one card from the infection discard pile out of the game for good. It can also be
							played in the moment right after an epidemic, before the discard pile is reshuffled.
						{/if}
					</dd>
				</div>
			{/each}
		</dl>
	</section>

	<section id="lose">
		<h2>Losing</h2>
		<ul>
			<li>The outbreak track reaches <strong>eight</strong>.</li>
			<li>A disease needs a cube and its <strong>24 cubes are all on the board</strong>.</li>
			<li>The player deck cannot supply the two cards a player must draw.</li>
		</ul>
	</section>

	<section id="players">
		<h2>Player count and starting hands</h2>
		<p>
			This version supports <strong>two to six players</strong>. Each player starts with
			<strong>6 &minus; N cards</strong> in hand, where N is the number of players: four cards for two
			players, three for three, two for four, one for five and none for six. When nobody holds a city
			card, the first player is chosen at random; otherwise whoever holds the most populous city
			card goes first.
		</p>
	</section>

	<section id="online">
		<h2>Online play notes</h2>
		<ul>
			<li>
				<strong>Consent requests.</strong> Moving another player&rsquo;s pawn (Dispatcher or Airlift) and
				sharing knowledge need the other player to agree. They get an Approve or Decline prompt; the requester
				can withdraw the request.
			</li>
			<li>
				<strong>Event windows.</strong> Before infection and right after an epidemic, the game pauses so
				anyone holding a suitable event can play it. Each player either plays an event or passes; the game
				continues once everyone has passed.
			</li>
			<li>
				<strong>Private or open hands.</strong> The host can choose to show everyone&rsquo;s hands or
				keep them private. By default Introductory games are open and the other difficulties are private.
				Spectators see hands only when the room plays with open hands.
			</li>
			<li>
				<strong>Reconnecting.</strong> Refreshing the page or losing connection rejoins your seat
				automatically. The room link works as an invitation.
			</li>
			<li>
				<strong>Pass-and-play.</strong> With private hands, a hand-over screen hides everything until the
				next player taps reveal.
			</li>
		</ul>
	</section>

	<p><a class="btn primary" href="/play">Start playing</a></p>
</article>

<style>
	.lead {
		color: var(--muted);
		font-size: 1.08rem;
	}

	.toc {
		display: flex;
		flex-wrap: wrap;
		gap: 0.4rem 1rem;
		margin-bottom: 1.2rem;
	}

	section {
		margin-bottom: 1.6rem;
		scroll-margin-top: 4rem;
	}

	h2 {
		border-bottom: 1px solid var(--border);
		padding-bottom: 0.25rem;
	}

	li {
		margin-bottom: 0.4rem;
	}

	.tag {
		display: inline-block;
		margin: 0 0.15rem;
		padding: 0.05rem 0.5rem;
		border-radius: 999px;
		background: var(--c);
		color: var(--ink);
		font-size: 0.85rem;
		font-weight: 700;
		border: 1px solid var(--border);
	}

	.roles {
		display: grid;
		gap: 0.6rem;
		margin: 0;
	}

	.roles > div {
		background: var(--panel);
		border: 1px solid var(--border);
		border-radius: 8px;
		padding: 0.55rem 0.75rem;
	}

	dt {
		font-weight: 700;
		display: flex;
		align-items: center;
		gap: 0.5rem;
	}

	dd {
		margin: 0.15rem 0 0;
		color: var(--muted);
	}

	.swatch {
		display: inline-block;
		width: 0.9rem;
		height: 0.9rem;
		border-radius: 50%;
		border: 1px solid var(--border);
	}
</style>
