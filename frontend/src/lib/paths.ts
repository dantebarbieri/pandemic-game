/**
 * Where this game lives on the shared host (`paths.base` in vite.config.ts), without a trailing
 * slash. Pages use `resolve` from `$app/paths`; this is for code that also runs outside SvelteKit.
 */
export const BASE = '/pandemic';

/** The portal that lists every game, at the root of the shared host. */
export const ALL_GAMES_URL = '/';

/** Relative to the separate accounts client's API base. */
export const REVIEW_API = '/v1/me/reviews/pandemic/';
