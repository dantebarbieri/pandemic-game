# Credits and licenses

This is an unofficial fan project. It is not affiliated with or endorsed by the publisher of the board game that inspired it. All rules text, interface wording and artwork in this repository are original. No official art, logos, card designs or fonts are used.

## Interface, fonts and card art

### Fonts (self-hosted, no runtime requests)

| Font | Use | Author | License | Delivered by |
| --- | --- | --- | --- | --- |
| Fraunces (variable) | Display type: headings, wordmark, numerals, card titles | Undercase Type | SIL Open Font License 1.1 | `@fontsource-variable/fraunces` |
| Figtree (variable) | Interface text | Erik Kennedy | SIL Open Font License 1.1 | `@fontsource-variable/figtree` |

Only the Latin subset of each family is bundled (about 57 KB of woff2 in total) and both are loaded with `font-display: swap`. The `@fontsource-variable` packages are MIT licensed wrappers around the OFL font files.

### Original artwork

Everything below was drawn or generated for this project (SVG paths, CSS gradients and small TypeScript helpers) and is covered by the repository license.

- Wordmark, logo and favicon (`frontend/static/logo.svg`, `favicon.svg`) and the social preview image (`frontend/static/og.png`).
- City card faces: a skyline motif per disease color, generated from this project's own city data by `frontend/src/lib/art/skyline.ts`.
- The five event illustrations, the epidemic card design and the seven role emblems (`frontend/src/lib/components/cards/`, `frontend/src/lib/components/ui/`).
- The icon set (`frontend/src/lib/art/icons.ts`), the cure vials, cube pips and track markers.
- The graticule and city-network backdrop used on the landing page (`frontend/src/lib/art/network.ts`).
- Seat avatars are drawn from a player's initial and a role-neutral color.

### Rules

Rule behavior is re-implemented from scratch in original wording. See `docs/rules-trace.md` for how the rules were derived.

## World map and effects

| Asset | Source | License | URL |
| --- | --- | --- | --- |
| Continent silhouettes (`frontend/src/lib/game/land.ts`) | Natural Earth, 1:110m physical vectors, `ne_110m_land` | Public domain | https://www.naturalearthdata.com/downloads/110m-physical-vectors/110m-land/ |

The land outline is simplified from the Natural Earth data (GeoJSON mirror: https://raw.githubusercontent.com/nvkelso/natural-earth-vector/master/geojson/ne_110m_land.geojson) and projected by `frontend/scripts/build-land.py`; rerun it to regenerate the file. The result is a single SVG path of about 14 KB. Natural Earth asks for no attribution; it is credited here as a courtesy.

Everything else on the board is original and covered by the repository license: the ocean and graticule layers, route curves, city nodes, cube, pawn and research-station glyphs (`frontend/src/lib/components/fx/`), the effect timelines and banners (`frontend/src/lib/fx/`), and the end-of-game emblems and rays in `GameOver.svelte`. They use no images, sprites, audio or animation libraries.
