import { expect, type Locator, type Page } from '@playwright/test';

/** Scenes without an event batch: the final state is shown as soon as the page is ready. */
export const STATIC_SCENES = [
	'lobby',
	'local-setup',
	'board',
	'hand',
	'discard',
	'planning',
	'forecast-barrier',
	'victory-pending'
] as const;
/** Scenes that deliver an event batch, so the effects can be watched with `autoplay=1`. */
export const EVENT_SCENES = [
	'outbreak',
	'epidemic',
	'cure',
	'eradicated',
	'won',
	'lost-outbreaks',
	'lost-cubes',
	'lost-deck'
] as const;
export const SCENES = [...STATIC_SCENES, ...EVENT_SCENES] as const;
export type SceneName = (typeof SCENES)[number];

/** Time given to effects and transitions to finish after a scene reaches its final state. */
export const SETTLE_MS = 2500;

export interface SceneOptions {
	autoplay?: boolean;
	/** Hide the lab's own toolbar so only the game is on screen (used by captures). */
	clean?: boolean;
}

export function labUrl(scene: SceneName, { autoplay = false, clean = false }: SceneOptions = {}): string {
	const query = new URLSearchParams({ scene });
	if (autoplay) query.set('autoplay', '1');
	if (clean) query.set('clean', '1');
	return `/lab?${query}`;
}

export function labRoot(page: Page, scene: SceneName): Locator {
	return page.locator(`.lab-root[data-lab-scene="${scene}"]`);
}

/** Scenes that render a page rather than a game, so there is no map. */
const NO_MAP: readonly string[] = ['lobby', 'local-setup'];

/** Open a lab scene and wait until it is built (and, when autoplaying, until its events landed). */
export async function openScene(page: Page, scene: SceneName, options: SceneOptions = {}): Promise<Locator> {
	await page.goto(labUrl(scene, options));
	const root = labRoot(page, scene);
	await expect(root).toHaveAttribute('data-lab-ready', 'true');
	await expect(root).not.toHaveAttribute('data-lab-kind', 'error');
	if (options.autoplay && (EVENT_SCENES as readonly string[]).includes(scene)) {
		await expect(root).toHaveAttribute('data-lab-phase', 'final');
		await expect(root).not.toHaveAttribute('data-lab-plays', '0');
	}
	if (!NO_MAP.includes(scene)) {
		await expect(page.getByRole('group', { name: /World map/i })).toBeVisible();
	}
	return root;
}

/** Re-run the scene's events through the same button a person would click. */
export async function replayScene(page: Page, scene: SceneName): Promise<void> {
	const root = labRoot(page, scene);
	const before = Number(await root.getAttribute('data-lab-plays'));
	await page.getByRole('button', { name: 'Replay scene' }).click();
	await expect(root).toHaveAttribute('data-lab-plays', String(before + 1));
	await expect(root).toHaveAttribute('data-lab-phase', 'final');
}

/** Pick the app's own Animation setting ("Motion: off" is value `reduced`). */
export async function setMotion(page: Page, pref: 'auto' | 'full' | 'reduced'): Promise<void> {
	await page.getByLabel('Animation').selectOption(pref);
	if (pref !== 'auto') await expect(page.locator('html')).toHaveAttribute('data-motion', pref);
}

export async function setTheme(page: Page, theme: 'Light' | 'Auto' | 'Dark'): Promise<void> {
	await page.getByRole('radiogroup', { name: 'Colour theme' }).getByRole('radio', { name: theme }).click();
}

/**
 * Make `crypto.getRandomValues` produce a fixed 64-bit game seed for the setup form. Only the
 * two-word draw that `randomSeed()` makes is replaced; anything else gets real randomness.
 */
export async function useFixedSeed(page: Page, seed: number): Promise<void> {
	await page.addInitScript((value) => {
		const original = crypto.getRandomValues.bind(crypto);
		crypto.getRandomValues = (<T extends ArrayBufferView>(array: T): T => {
			if (array instanceof Uint32Array && array.length === 2) {
				array[0] = 0;
				array[1] = value;
				return array;
			}
			return original(array as ArrayBufferView<ArrayBuffer>) as unknown as T;
		}) as typeof crypto.getRandomValues;
	}, seed);
}

export interface LocalGameOptions {
	players?: number;
	difficulty?: 'Introductory' | 'Standard' | 'Heroic';
	/** `open` shows every hand, so there is no hand-over screen between turns. */
	hands?: 'default' | 'open' | 'private';
	seed?: number;
	/** Pause (ms) after each step, so a recording stays readable. */
	beat?: number;
}

/** Start a local pass-and-play game through the real setup form. */
export async function startLocalGame(page: Page, options: LocalGameOptions = {}): Promise<void> {
	const { players = 2, difficulty = 'Introductory', hands = 'open', seed, beat = 0 } = options;
	const pause = () => (beat ? page.waitForTimeout(beat) : Promise.resolve());
	if (seed !== undefined) await useFixedSeed(page, seed);
	await page.goto('/');
	await pause();
	await page.getByRole('link', { name: /local pass-and-play/i }).click();
	await expect(page.getByRole('radiogroup', { name: /number of players/i })).toBeVisible();
	await pause();
	await page.getByRole('radiogroup', { name: /number of players/i }).getByRole('radio', { name: String(players), exact: true }).click();
	await pause();
	await page.getByRole('radio', { name: new RegExp(`^${difficulty}`) }).check();
	await pause();
	await page.getByLabel(/^Hands/).selectOption(hands);
	await pause();
	await page.getByRole('button', { name: /deal the cards/i }).click();
	await expect(page.getByRole('group', { name: /World map/i })).toBeVisible();
}

/** Dismiss a hand-over screen if the current seat has one. */
export async function revealIfHandoff(page: Page): Promise<void> {
	const reveal = page.getByRole('button', { name: /show my hand/i });
	if (await reveal.isVisible()) await reveal.click();
}

/** The number in the game's "Turn N" chip. */
export async function turnNumber(page: Page): Promise<number> {
	const chip = page.getByText(/^Turn \d+$/).first();
	if (!(await chip.isVisible())) return NaN;
	return Number(/\d+/.exec((await chip.textContent()) ?? '')?.[0] ?? NaN);
}

/**
 * After the actions are used up, walk through the draw and infection steps (passing on any event
 * window and hand-over screen) until the next turn begins.
 */
export async function finishTurn(page: Page, from: number): Promise<void> {
	const pass = page.getByRole('button', { name: 'Pass', exact: true });
	const end = page.getByRole('button', { name: /^(End turn|Claim victory)$/ });
	await expect
		.poll(
			async () => {
				await revealIfHandoff(page);
				if (await end.isVisible()) await end.click();
				if (await pass.isVisible()) await pass.click();
				return turnNumber(page);
			},
			{ timeout: 30_000, intervals: [250, 250, 500] }
		)
		.toBe(from + 1);
}

/** Animations that are still running or that would never end. */
export async function activeAnimations(page: Page): Promise<string[]> {
	return page.evaluate(() =>
		document
			.getAnimations()
			.filter((a) => {
				const timing = a.effect?.getComputedTiming();
				return a.playState === 'running' || timing?.iterations === Infinity;
			})
			.map((a) => {
				const target = a.effect && 'target' in a.effect ? (a.effect as KeyframeEffect).target : null;
				const name = a instanceof CSSAnimation ? a.animationName : a instanceof CSSTransition ? a.transitionProperty : a.constructor.name;
				const el = target instanceof Element ? `${target.tagName.toLowerCase()}${target.className && typeof target.className === 'string' ? '.' + target.className.trim().split(/\s+/).join('.') : ''}` : '?';
				return `${name} on ${el}`;
			})
	);
}

/** Press Tab until `target` has focus; returns how many presses it took. */
export async function tabTo(page: Page, target: Locator, maxPresses = 150): Promise<number> {
	const handle = await target.elementHandle();
	if (!handle) throw new Error('tabTo: the target is not in the page');
	for (let presses = 1; presses <= maxPresses; presses++) {
		await page.keyboard.press('Tab');
		if (await handle.evaluate((el) => el === document.activeElement)) return presses;
	}
	throw new Error(`tabTo: focus did not reach the target within ${maxPresses} Tab presses`);
}

export interface FocusRing {
	focusVisible: boolean;
	outlineWidth: number;
	outlineStyle: string;
	boxShadow: string;
}

/** What the focused element, or the element inside it that draws the ring, looks like. */
export async function focusRing(page: Page): Promise<FocusRing> {
	return page.evaluate(() => {
		const el = document.activeElement as HTMLElement | SVGElement | null;
		if (!el) throw new Error('nothing has focus');
		const look = (node: Element) => {
			const cs = getComputedStyle(node);
			return { w: parseFloat(cs.outlineWidth) || 0, style: cs.outlineStyle, shadow: cs.boxShadow };
		};
		const own = look(el);
		return {
			focusVisible: el.matches(':focus-visible'),
			outlineWidth: own.w,
			outlineStyle: own.style,
			boxShadow: own.shadow
		};
	});
}

export function hasVisibleRing(ring: FocusRing): boolean {
	return ring.focusVisible && ((ring.outlineStyle !== 'none' && ring.outlineWidth > 0) || ring.boxShadow !== 'none');
}
