<script lang="ts">
	import { resolve } from '$app/paths';
	import type { IconName } from '#lib/art/icons.ts';
	import { NET_EDGES, NET_H, NET_NODES, NET_W } from '#lib/art/network.ts';
	import Icon from '#lib/components/ui/Icon.svelte';
	import InstallCard from '#lib/components/InstallCard.svelte';
	import Logo from '#lib/components/ui/Logo.svelte';

	const DISEASE_VARS = ['--disease-blue', '--disease-yellow', '--disease-black', '--disease-red'];
	const lonX = (lon: number) => ((lon + 135) / 300) * NET_W;
	const latY = (lat: number) => ((66 - lat) / 108) * NET_H;
	const meridians = [-120, -90, -60, -30, 0, 30, 60, 90, 120, 150].map(lonX);
	const parallels = [60, 45, 30, 15, 0, -15, -30].map(latY);
	const pulsing = new Set([5, 17, 31, 40]);

	const features: { icon: IconName; title: string; text: string }[] = [
		{
			icon: 'globe',
			title: 'Online rooms',
			text: 'Create a room, share the four-letter code or link, and start once everybody is seated. Two to six players, with a spectator seat for anyone watching.'
		},
		{
			icon: 'cards',
			title: 'Pass-and-play',
			text: 'No server needed: the rules engine runs in your browser. Pandemic is cooperative, so every hand stays face up for the whole table.'
		},
		{
			icon: 'eye',
			title: 'Clear at a glance',
			text: 'Every disease has its own color, letter and shape, and every action is a button, so the game works by keyboard and on a phone.'
		}
	];

	const steps: { icon: IconName; title: string; text: string }[] = [
		{ icon: 'move', title: 'Act', text: 'Spend up to four actions: travel, treat, build, share or cure.' },
		{ icon: 'cards', title: 'Draw', text: 'Take two player cards. Epidemics hide in the pile.' },
		{ icon: 'virus', title: 'Infect', text: 'Reveal infection cards and drop cubes on those cities.' },
		{ icon: 'users', title: 'Pass', text: 'The next specialist takes over. Plan together.' }
	];

	const facts: [string, string][] = [
		['2–6', 'players'],
		['48', 'cities'],
		['4', 'diseases'],
		['3', 'difficulty levels']
	];
</script>

<svelte:head>
	<title>Pandemic: cooperative board game online</title>
</svelte:head>

<section class="hero">
	<svg
		class="backdrop"
		viewBox="0 0 {NET_W} {NET_H}"
		preserveAspectRatio="xMidYMid slice"
		aria-hidden="true"
		focusable="false"
	>
		<g class="grat">
			{#each meridians as x (x)}<path d="M{x} 0V{NET_H}" />{/each}
			{#each parallels as y (y)}<path d="M0 {y}H{NET_W}" />{/each}
		</g>
		<path class="edges" d={NET_EDGES} />
		{#each NET_NODES as [x, y, d], i (i)}
			{#if pulsing.has(i)}<circle class="ping" cx={x} cy={y} r="6" style:fill="var({DISEASE_VARS[d]})" />{/if}
			<circle class="node" cx={x} cy={y} r="3.4" style:fill="var({DISEASE_VARS[d]})" />
		{/each}
	</svg>

	<div class="inner">
		<div class="mark"><Logo size={88} /></div>
		<p class="eyebrow">A fan-made cooperative board game</p>
		<h1>Pandemic</h1>
		<p class="rule" aria-hidden="true"><i></i></p>
		<p class="lead">
			Work together as a team of specialists to cure four diseases before they overrun the world.
			Play online with friends in a shared room, or pass one device around the table.
		</p>
		<div class="cta">
			<a class="btn primary big" href={resolve('play')}><Icon name="globe" size={18} /> Play online</a>
			<a class="btn big" href={resolve('play?mode=local')}><Icon name="cards" size={18} /> Local pass-and-play</a>
			<a class="btn big ghost" href={resolve('/rules')}><Icon name="info" size={18} /> Rules</a>
		</div>
		<InstallCard />
		<ul class="facts" aria-label="At a glance">
			{#each facts as [n, label] (label)}
				<li><b class="num">{n}</b> <span>{label}</span></li>
			{/each}
		</ul>
	</div>
</section>

<section class="cards" aria-label="Ways to play">
	{#each features as f (f.title)}
		<article class="panel feature">
			<span class="ic"><Icon name={f.icon} size={22} /></span>
			<h2>{f.title}</h2>
			<p>{f.text}</p>
		</article>
	{/each}
</section>

<section class="turn" aria-labelledby="turn-h">
	<h2 id="turn-h" class="eyebrow">How a turn goes</h2>
	<ol>
		{#each steps as s, i (s.title)}
			<li>
				<span class="n">{i + 1}</span>
				<span class="ic"><Icon name={s.icon} size={20} /></span>
				<div>
					<strong>{s.title}</strong>
					<p>{s.text}</p>
				</div>
			</li>
		{/each}
	</ol>
	<p class="win muted">
		Win by curing all four diseases. Lose if the outbreak track fills, a color runs out of cubes, or
		the player deck cannot be drawn from.
	</p>
</section>

<style>
	.hero {
		position: relative;
		isolation: isolate;
		text-align: center;
		padding: 2.6rem 0.5rem 2.2rem;
		margin: -0.4rem -0.4rem 0;
		border-radius: var(--radius-lg);
		overflow: hidden;
	}

	.backdrop {
		position: absolute;
		inset: 0;
		z-index: -2;
		width: 100%;
		height: 100%;
		pointer-events: none;
		mask-image: radial-gradient(ellipse 85% 80% at 50% 45%, #000 20%, transparent 78%);
		-webkit-mask-image: radial-gradient(ellipse 85% 80% at 50% 45%, #000 20%, transparent 78%);
	}

	.hero::before {
		content: '';
		position: absolute;
		inset: 0;
		z-index: -1;
		pointer-events: none;
		background: radial-gradient(ellipse 46% 44% at 50% 56%, color-mix(in srgb, var(--bg) 82%, transparent), transparent);
	}

	.grat path {
		fill: none;
		stroke: var(--border-strong);
		stroke-width: 0.8;
		opacity: 0.5;
		stroke-dasharray: 2 5;
	}

	@media (max-width: 700px) {
		.hero::before {
			background:
				linear-gradient(
					180deg,
					transparent 20%,
					color-mix(in srgb, var(--bg) 86%, transparent) 38%,
					color-mix(in srgb, var(--bg) 86%, transparent) 78%,
					transparent 96%
				);
		}

		.backdrop {
			opacity: 0.8;
		}
	}

	.edges {
		fill: none;
		stroke: var(--edge);
		stroke-width: 0.9;
		opacity: 0.5;
	}

	.node {
		stroke: var(--bg);
		stroke-width: 1;
		opacity: 0.9;
	}

	.ping {
		opacity: 0;
		transform-box: fill-box;
		transform-origin: center;
		animation: net-ping 3.8s ease-out infinite;
	}

	.ping:nth-of-type(2n) {
		animation-delay: 1.4s;
	}

	@keyframes net-ping {
		0% {
			opacity: 0.55;
			transform: scale(0.6);
		}
		100% {
			opacity: 0;
			transform: scale(3.2);
		}
	}

	.inner {
		position: relative;
		display: grid;
		justify-items: center;
		gap: 0;
	}

	.mark {
		margin-bottom: 0.7rem;
		filter: drop-shadow(0 8px 22px color-mix(in srgb, var(--accent) 30%, transparent));
	}

	.eyebrow {
		font-family: var(--font);
		font-size: 0.78rem;
		font-weight: 800;
		letter-spacing: 0.2em;
		text-transform: uppercase;
		color: var(--accent-text);
		margin: 0 0 0.5rem;
	}

	h1 {
		font-size: clamp(3rem, 12vw, 5.6rem);
		font-weight: 700;
		letter-spacing: 0.01em;
		line-height: 1;
		margin: 0;
		text-shadow: 0 4px 30px color-mix(in srgb, var(--accent) 22%, transparent);
	}

	.rule {
		display: flex;
		align-items: center;
		width: min(16rem, 70%);
		margin: 1rem 0 1.1rem;
	}

	.rule::before,
	.rule::after {
		content: '';
		flex: 1;
		height: 1px;
		background: linear-gradient(90deg, transparent, var(--accent));
	}

	.rule::after {
		transform: scaleX(-1);
	}

	.rule i {
		width: 0.5rem;
		height: 0.5rem;
		margin: 0 0.7rem;
		rotate: 45deg;
		background: var(--accent);
	}

	.lead {
		max-width: 38rem;
		margin: 0 auto 1.7rem;
		font-size: clamp(1.02rem, 2.6vw, 1.2rem);
		line-height: 1.6;
		color: var(--fg);
		opacity: 0.88;
	}

	.cta {
		display: flex;
		flex-wrap: wrap;
		gap: 0.7rem;
		justify-content: center;
	}

	.facts {
		list-style: none;
		display: flex;
		flex-wrap: wrap;
		justify-content: center;
		gap: 0.5rem 1.8rem;
		margin: 1.9rem 0 0;
		padding: 0;
		color: var(--muted);
		font-size: 0.9rem;
	}

	.facts li {
		display: inline-flex;
		align-items: baseline;
		gap: 0.4rem;
	}

	.facts b {
		font-family: var(--font-display);
		font-size: 1.5rem;
		font-weight: 700;
		color: var(--fg-strong);
	}

	.cards {
		display: grid;
		gap: 1rem;
		grid-template-columns: repeat(auto-fit, minmax(15.5rem, 1fr));
		margin-top: 1.8rem;
	}

	.feature {
		padding: 1.2rem 1.2rem 1.1rem;
		transition:
			transform 0.2s var(--ease),
			border-color 0.2s var(--ease),
			box-shadow 0.2s var(--ease);
	}

	.feature:hover {
		transform: translateY(-3px);
		border-color: var(--border-strong);
		box-shadow:
			inset 0 1px 0 var(--hairline-hi),
			var(--shadow-md);
	}

	.feature h2 {
		display: block;
		margin: 0.85rem 0 0.4rem;
		font-family: var(--font-display);
		font-size: 1.3rem;
		font-weight: 650;
		text-transform: none;
		letter-spacing: -0.01em;
		color: var(--fg-strong);
	}

	.feature h2::before {
		display: none;
	}

	.feature p {
		margin: 0;
		color: var(--muted);
		line-height: 1.55;
	}

	.ic {
		display: inline-grid;
		place-items: center;
		width: 2.7rem;
		height: 2.7rem;
		border-radius: 12px;
		background: color-mix(in srgb, var(--accent) 16%, var(--panel-2));
		color: var(--accent-text);
		box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--accent) 32%, transparent);
	}

	.turn {
		margin-top: 2.6rem;
		text-align: center;
	}

	.turn .eyebrow {
		margin-bottom: 1rem;
	}

	.turn ol {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.8rem;
		grid-template-columns: repeat(auto-fit, minmax(13rem, 1fr));
		text-align: left;
	}

	.turn li {
		position: relative;
		display: flex;
		gap: 0.8rem;
		align-items: flex-start;
		padding: 0.9rem 1rem 0.9rem 0.9rem;
		border: 1px solid var(--border);
		border-radius: var(--radius);
		background: color-mix(in srgb, var(--panel) 70%, transparent);
	}

	.turn .ic {
		flex: none;
		width: 2.3rem;
		height: 2.3rem;
		border-radius: 50%;
	}

	.turn .n {
		position: absolute;
		top: 0.35rem;
		right: 0.7rem;
		font-family: var(--font-display);
		font-size: 1.6rem;
		font-weight: 700;
		color: var(--border-strong);
		line-height: 1;
	}

	.turn strong {
		font-family: var(--font-display);
		font-size: 1.1rem;
		color: var(--fg-strong);
	}

	.turn li p {
		margin: 0.15rem 0 0;
		font-size: 0.9rem;
		line-height: 1.45;
		color: var(--muted);
	}

	.win {
		max-width: 40rem;
		margin: 1.2rem auto 0;
		font-size: 0.92rem;
	}
</style>
