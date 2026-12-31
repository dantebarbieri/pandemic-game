<script lang="ts">
	import { resolve } from '$app/paths';
	import { DISEASES, EVENT_INFO, ROLE_INFO } from '#lib/game/info.ts';
	import { COLORS, EVENT_KINDS, ROLES } from '#lib/play/types.ts';
	import DiseaseMark from '#lib/components/DiseaseMark.svelte';
	import EventArt from '#lib/components/cards/EventArt.svelte';
	import Icon from '#lib/components/ui/Icon.svelte';
	import RoleBadge from '#lib/components/ui/RoleBadge.svelte';

	const sections = [
		['goal', 'Goal'],
		['turn', 'Your turn'],
		['actions', 'Actions'],
		['roles', 'Roles'],
		['events', 'Event cards'],
		['lose', 'Losing'],
		['players', 'Player count'],
		['online', 'Online notes'],
		['credits', 'Credits']
	] as const;
</script>

<svelte:head>
	<title>Rules · Pandemic</title>
</svelte:head>

<div class="page">
	<header class="intro">
		<p class="eyebrow">Guide</p>
		<h1>How to play</h1>
		<p class="lead">
			A short guide to this online version. It is written for this implementation and is not the
			official rulebook.
		</p>
	</header>

	<nav class="toc" aria-label="On this page">
		<p class="toc-title">On this page</p>
		<ol>
			{#each sections as [id, label], i (id)}
				<li><a href="#{id}"><span class="n">{i + 1}</span>{label}</a></li>
			{/each}
		</ol>
	</nav>

	<article class="rules">
		<section id="goal">
			<h2>Goal</h2>
			<p>
				The team wins together by discovering a cure for all four diseases: <span class="dis">
					{#each COLORS as c (c)}
						<span class="tag" style:--c={DISEASES[c].cssVar} style:--ink={DISEASES[c].ink}
							><span class="mk" aria-hidden="true"><DiseaseMark color={c} size={16} letter={false} /></span>{DISEASES[c].letter}
							{DISEASES[c].name}</span
						>
					{/each}
				</span>
				The win is immediate, even in the middle of a turn. Everyone loses together if a loss condition
				is reached first.
			</p>
			<p>
				Every disease has a color, a letter and a shape on the map and in your hand, so the game
				can be read without relying on color alone.
			</p>
		</section>

		<section id="turn">
			<h2>Your turn</h2>
			<ol class="steps">
				<li>
					Take up to <strong>four actions</strong>. Until you press <em>End turn</em>, the team can
					<em>Undo</em> the newest step or <em>Reset</em> the turn. (If an event such as Forecast reveals
					hidden cards, the steps before it lock, and Reset goes back only to just after it.) Pressing
					<em>End turn</em> commits the turn, and only then do the draws and infections follow. When all four
					cures are found, the button reads <em>Claim victory</em> and ends the game without further draws.
				</li>
				<li>Draw <strong>two cards</strong> from the player deck. Epidemic cards are resolved at once.</li>
				<li>If you hold more than <strong>seven cards</strong>, discard down to seven. Event cards may be played instead of discarding.</li>
				<li>
					Infect cities: reveal as many infection cards as the current <strong>infection rate</strong>
					and add one cube of the city&rsquo;s color to each.
				</li>
			</ol>
			<p>
				A city never holds more than three cubes of a color. Adding a fourth causes an
				<strong>outbreak</strong>: every connected city receives one cube of that color instead. If that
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
				<li><strong>Treat</strong> one cube of a color in your city. Once a disease is cured, a single action clears every cube of that color from the city.</li>
				<li><strong>Share knowledge</strong> with another player in the same city: hand over the card of that city (the Researcher may give any city card). Both players must agree.</li>
				<li><strong>Discover a cure</strong> at a station by discarding five cards of one color (four for the Scientist).</li>
			</ul>
			<p>
				A cured disease with no cubes left on the board is <strong>eradicated</strong>. It can never
				spread again.
			</p>
		</section>

		<section id="roles">
			<h2>Roles</h2>
			<p>Each player receives a different role at the start. Each one bends one rule in the team&rsquo;s favor.</p>
			<dl class="cards">
				{#each ROLES as r (r)}
					<div class="item">
						<RoleBadge role={r} size={44} />
						<div>
							<dt>{ROLE_INFO[r].name}</dt>
							<dd>{ROLE_INFO[r].ability}</dd>
						</div>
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
			<dl class="cards">
				{#each EVENT_KINDS as e (e)}
					<div class="item">
						<span class="art" aria-hidden="true"><EventArt kind={e} /></span>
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
					<strong>Open hands.</strong> Pandemic is cooperative, so every hand is always visible to every
					player and spectator. Only the hidden decks stay secret, along with the cards a Forecast reveals
					to the player rearranging them. Seeing a hand does not let you play it: each player still acts
					on their own turn and approves their own trades.
				</li>
				<li>
					<strong>Reconnecting.</strong> Refreshing the page or losing connection rejoins your seat
					automatically. The room link works as an invitation.
				</li>
				<li>
					<strong>Pass-and-play.</strong> The screen follows whoever has to act next, and the
					&ldquo;Viewing as&rdquo; menu switches seats, for example to play an event card out of turn.
				</li>
			</ul>
		</section>

		<section id="credits">
			<h2>Credits</h2>
			<p>
				This is an unofficial fan project and is not affiliated with or endorsed by the publisher of
				the board game. The rules are re-implemented in original wording, and every illustration,
				emblem, card design and icon on this site was drawn for it as inline SVG or CSS.
			</p>
			<ul>
				<li>
					<strong>Fraunces</strong> (headings and numbers) by Undercase Type, licensed under the SIL
					Open Font License 1.1.
				</li>
				<li>
					<strong>Figtree</strong> (interface text) by Erik Kennedy, licensed under the SIL Open Font
					License 1.1.
				</li>
				<li>
					Both fonts are self-hosted through the <code>@fontsource-variable</code> packages, so the
					page makes no font requests to third parties.
				</li>
				<li>
					Land outlines come from <strong>Natural Earth</strong> (public domain). Map projections
					and the rotating globe use <strong>d3-geo</strong> and the versor drag technique by Mike
					Bostock (ISC license); the approach was adapted from the author's own attacks viewer.
				</li>
				<li>
					The full list of assets and licenses is kept in <code>docs/credits.md</code> in the
					project repository.
				</li>
			</ul>
		</section>

		<p class="cta">
			<a class="btn primary big" href={resolve('play')}><Icon name="cards" size={18} /> Start playing</a>
		</p>
	</article>
</div>

<style>
	.page {
		display: grid;
		gap: 0 2.5rem;
		grid-template-columns: minmax(0, 1fr);
		max-width: 62rem;
		margin: 0 auto;
	}

	@media (min-width: 980px) {
		.page {
			grid-template-columns: 13rem minmax(0, 1fr);
			grid-template-areas:
				'intro intro'
				'toc article';
		}

		.intro {
			grid-area: intro;
		}

		.toc {
			grid-area: toc;
			position: sticky;
			top: 5rem;
			align-self: start;
		}

		.rules {
			grid-area: article;
		}
	}

	.intro {
		margin-bottom: 1.2rem;
	}

	.eyebrow {
		margin: 0 0 0.3rem;
		font-size: 0.76rem;
		font-weight: 800;
		letter-spacing: 0.2em;
		text-transform: uppercase;
		color: var(--accent-text);
	}

	h1 {
		margin: 0 0 0.5rem;
		font-size: var(--text-3xl, clamp(2.2rem, 6vw, 3.2rem));
		line-height: 1.05;
	}

	.lead {
		margin: 0;
		max-width: 38rem;
		color: var(--muted);
		font-size: 1.1rem;
		line-height: 1.55;
	}

	.toc {
		margin-bottom: 1.6rem;
		padding: 0.8rem 0.9rem;
		border: 1px solid var(--border);
		border-radius: var(--radius);
		background: var(--panel);
		box-shadow: var(--shadow-sm);
	}

	.toc-title {
		margin: 0 0 0.45rem;
		font-size: 0.72rem;
		font-weight: 800;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--muted);
	}

	.toc ol {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-wrap: wrap;
		gap: 0.2rem 0.4rem;
	}

	@media (min-width: 980px) {
		.toc ol {
			display: grid;
			gap: 0.1rem;
		}
	}

	.toc li {
		margin: 0;
	}

	.toc a {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		padding: 0.3rem 0.6rem 0.3rem 0.4rem;
		border-radius: 999px;
		color: var(--fg);
		text-decoration: none;
		font-size: 0.92rem;
		transition:
			background 0.14s var(--ease),
			color 0.14s var(--ease);
	}

	@media (pointer: coarse) {
		.toc a {
			min-height: 2.75rem;
		}
	}

	.toc a:hover {
		background: color-mix(in srgb, var(--accent) 14%, transparent);
		color: var(--fg-strong);
	}

	.n {
		display: inline-grid;
		place-items: center;
		width: 1.3rem;
		height: 1.3rem;
		border-radius: 50%;
		font-size: 0.72rem;
		font-weight: 800;
		background: var(--panel-3);
		color: var(--muted);
	}

	.rules {
		min-width: 0;
		max-width: 44rem;
		line-height: 1.6;
	}

	section {
		margin-bottom: 2.2rem;
		scroll-margin-top: 5rem;
	}

	h2 {
		display: flex;
		align-items: center;
		gap: 0.6rem;
		margin: 0 0 0.7rem;
		padding-bottom: 0.4rem;
		font-size: 1.6rem;
		border-bottom: 1px solid var(--border);
	}

	h2::before {
		content: '';
		flex: none;
		width: 0.55rem;
		height: 0.55rem;
		rotate: 45deg;
		background: var(--accent);
		box-shadow: 0 0 10px color-mix(in srgb, var(--accent) 60%, transparent);
	}

	h3 {
		margin: 1.2rem 0 0.4rem;
		font-size: 1.2rem;
	}

	p {
		margin: 0 0 0.8rem;
	}

	ul {
		padding-left: 1.2rem;
	}

	li {
		margin-bottom: 0.45rem;
	}

	li::marker {
		color: var(--accent-text);
	}

	.steps {
		counter-reset: step;
		list-style: none;
		padding: 0;
		display: grid;
		gap: 0.55rem;
		margin: 0 0 1rem;
	}

	.steps li {
		counter-increment: step;
		position: relative;
		margin: 0;
		padding: 0.6rem 0.8rem 0.6rem 3rem;
		border: 1px solid var(--border);
		border-radius: var(--radius);
		background: var(--panel);
	}

	.steps li::before {
		content: counter(step);
		position: absolute;
		left: 0.75rem;
		top: 50%;
		translate: 0 -50%;
		width: 1.6rem;
		height: 1.6rem;
		display: grid;
		place-items: center;
		border-radius: 50%;
		font-family: var(--font-display);
		font-weight: 800;
		background: var(--accent);
		color: var(--accent-ink);
	}

	.tag {
		display: inline-flex;
		align-items: center;
		gap: 0.3rem;
		margin: 0.1rem 0.15rem;
		padding: 0.05rem 0.6rem 0.05rem 0.3rem;
		border-radius: 999px;
		background: var(--c);
		color: var(--ink);
		font-size: 0.85rem;
		font-weight: 700;
		border: 1px solid var(--border);
	}

	.mk {
		display: inline-grid;
		place-items: center;
		line-height: 0;
	}

	.cards {
		display: grid;
		gap: 0.6rem;
		margin: 0;
	}

	@media (min-width: 640px) {
		.cards {
			grid-template-columns: repeat(2, minmax(0, 1fr));
		}
	}

	.item {
		display: flex;
		align-items: flex-start;
		gap: 0.8rem;
		background: linear-gradient(180deg, color-mix(in srgb, white 3%, var(--panel)), var(--panel));
		border: 1px solid var(--border);
		border-radius: var(--radius);
		padding: 0.7rem 0.85rem;
		box-shadow: var(--shadow-sm);
		line-height: 1.45;
	}

	.item :global(.badge) {
		flex: none;
		margin-top: 0.1rem;
	}

	.art {
		flex: none;
		width: 4.6rem;
		aspect-ratio: 100 / 64;
		border-radius: 8px;
		overflow: hidden;
		background: linear-gradient(160deg, #4b6fd6, #14224f);
		box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.18);
	}

	dt {
		font-family: var(--font-display);
		font-weight: 700;
		font-size: 1.05rem;
		color: var(--fg-strong);
	}

	dd {
		margin: 0.2rem 0 0;
		font-size: 0.92rem;
		color: var(--muted);
	}

	code {
		font-family: var(--mono);
		font-size: 0.88em;
		padding: 0.05rem 0.3rem;
		border-radius: 4px;
		background: var(--panel-3);
	}

	.cta {
		margin-top: 2rem;
	}
</style>
