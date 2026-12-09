<script lang="ts">
	import type { EventKind } from '#lib/play/types.ts';

	interface Props {
		kind: EventKind;
	}

	let { kind }: Props = $props();
</script>

<!-- Original illustrations, drawn in a 100x64 window. Colours come from the card (--ink, --glow). -->
<svg class="art" viewBox="0 0 100 64" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
	{#if kind === 'Airlift'}
		<g class="soft">
			<path d="M-4 52c14-6 30-5 46-1" />
			<path d="M60 12c14 2 28 0 46-6" />
		</g>
		<path class="trail" d="M12 52C26 14 58 6 84 30" />
		<circle class="solid" cx="12" cy="52" r="3.4" />
		<circle class="ring" cx="12" cy="52" r="6.4" />
		<g transform="translate(84 33) scale(1.2) translate(-12 -21)">
			<path class="solid" d="M12 21s6.5-5.8 6.5-11A6.5 6.5 0 0 0 5.5 10c0 5.2 6.5 11 6.5 11z" />
			<circle class="pupil" cx="12" cy="10" r="2.4" />
		</g>
		<g class="solid" transform="translate(52 20) rotate(48) scale(1.55) translate(-12 -12)">
			<path
				d="M12 2.8c1 0 1.7 1 1.7 2.4v4.4l7.3 4.6v2.2l-7.3-2.2v4.2l2 1.6v1.8L12 20.4l-3.7 1.4v-1.8l2-1.6v-4.2L3 16.8v-2.2l7.3-4.6V5.2c0-1.4.7-2.4 1.7-2.4z"
			/>
		</g>
	{:else if kind === 'Forecast'}
		<g class="soft">
			<circle cx="50" cy="26" r="21" />
			<circle cx="50" cy="26" r="30" />
		</g>
		<path class="solid faint" d="M14 26C26 8 74 8 86 26 74 44 26 44 14 26z" />
		<path class="line" d="M14 26C26 8 74 8 86 26 74 44 26 44 14 26z" />
		<circle class="solid" cx="50" cy="26" r="10.5" />
		<circle class="pupil" cx="50" cy="26" r="4.8" />
		<circle class="solid" cx="53.5" cy="22.5" r="1.8" />
		<g class="cards">
			<rect x="30" y="46" width="14" height="19" rx="2.2" transform="rotate(-14 37 56)" />
			<rect x="43" y="46" width="14" height="19" rx="2.2" />
			<rect x="56" y="46" width="14" height="19" rx="2.2" transform="rotate(14 63 56)" />
		</g>
	{:else if kind === 'GovernmentGrant'}
		<g class="soft">
			<circle cx="50" cy="40" r="30" />
		</g>
		<path class="solid" d="M18 29 50 11l32 18z" />
		<g class="solid faint">
			<rect x="25" y="33" width="7" height="17" rx="1.2" />
			<rect x="38" y="33" width="7" height="17" rx="1.2" />
			<rect x="55" y="33" width="7" height="17" rx="1.2" />
			<rect x="68" y="33" width="7" height="17" rx="1.2" />
		</g>
		<rect class="solid" x="20" y="51" width="60" height="4.5" rx="1.2" />
		<rect class="solid" x="14" y="56" width="72" height="5" rx="1.2" />
		<g transform="translate(79 13)">
			<circle class="solid" r="9.5" />
			<circle class="ring dark" r="6.4" />
			<path class="line dark" d="M0 -3.4v6.8M-2.8 -1.4h4.4a1.6 1.6 0 0 1 0 3.2h-3.2a1.6 1.6 0 0 0 0 3.2h4.4" />
		</g>
	{:else if kind === 'OneQuietNight'}
		<g class="soft">
			<circle cx="46" cy="28" r="26" />
		</g>
		<path class="solid" d="M58 6a24 24 0 1 0 19 38 20 20 0 0 1-19-38z" />
		<g class="solid">
			<path d="M80 12l1.4 3.4 3.4 1.4-3.4 1.4L80 21.6l-1.4-3.4-3.4-1.4 3.4-1.4z" />
			<path d="M20 12l1 2.4 2.4 1-2.4 1L20 19l-1-2.6-2.4-1 2.4-1z" />
			<path d="M88 34l.8 2 2 .8-2 .8-.8 2-.8-2-2-.8 2-.8z" />
			<circle cx="68" cy="9" r="1.2" />
			<circle cx="12" cy="34" r="1.2" />
		</g>
		<g class="solid faint">
			<path d="M0 64V52h8v-6h7v6h6V44h8v8h5v-9h7v9h7v-5h8v5h6v-7h8v7h6v-10h8v10h6v-6h5V64z" />
		</g>
	{:else}
		<g class="soft">
			<circle cx="50" cy="32" r="28" />
		</g>
		<path class="solid" d="M50 5 78 15v17c0 15-11 24-28 29C33 56 22 47 22 32V15z" />
		<path class="ring dark" d="M50 11 72 19v13c0 11-8 18-22 23C36 50 28 43 28 32V19z" />
		<g class="solid faint">
			<circle cx="39" cy="27" r="3.6" />
			<circle cx="61" cy="27" r="3.6" />
			<circle cx="50" cy="23" r="4.2" />
			<path d="M33 41c0-5 3-8 6-8s6 3 6 8zM55 41c0-5 3-8 6-8s6 3 6 8zM44 38c0-5 3-8 6-8s6 3 6 8z" />
		</g>
	{/if}
</svg>

<style>
	.art {
		display: block;
		width: 100%;
		height: 100%;
		--ink: #ffe3a1;
		--glow: rgba(255, 227, 161, 0.2);
	}

	.solid {
		fill: var(--ink);
	}

	.solid.faint {
		fill-opacity: 0.55;
	}

	.line,
	.trail,
	.ring {
		fill: none;
		stroke: var(--ink);
		stroke-width: 1.6;
		stroke-linecap: round;
		stroke-linejoin: round;
	}

	.trail {
		stroke-dasharray: 1 4.2;
		stroke-width: 2.2;
	}

	.ring {
		stroke-width: 1.1;
		stroke-opacity: 0.8;
	}

	.dark {
		stroke: #4b3304;
	}

	.pupil {
		fill: #1b2347;
	}

	.soft circle,
	.soft path {
		fill: none;
		stroke: var(--glow);
		stroke-width: 1.2;
	}

	.cards rect {
		fill: #26397a;
		stroke: var(--ink);
		stroke-width: 1.1;
	}
</style>
