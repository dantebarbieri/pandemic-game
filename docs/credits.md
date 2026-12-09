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
- App icons (`frontend/static/icons/*.png`: 192, 512, maskable 512, Apple touch 180, favicon sizes). Rasterized from the same original logo motif by `frontend/scripts/build-icons.mjs` (headless Chromium, no third-party art or tools beyond the existing Playwright dependency).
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
| Continent outlines (`frontend/src/lib/map/land-data.ts`) | Natural Earth, 1:110m physical vectors, `ne_110m_land` | Public domain | https://www.naturalearthdata.com/downloads/110m-physical-vectors/110m-land/ |
| `d3-geo` 3.1 (map projections, graticule, sphere outline, great circles; runtime dependency, imported by name so unused projections are tree-shaken) | Mike Bostock and contributors | ISC | https://github.com/d3/d3-geo |
| Drag-to-rotate ("versor") maths (`frontend/src/lib/map/versor.ts`, ported from the same author's well-known globe-rotation technique) | Mike Bostock | ISC | https://observablehq.com/@d3/versor-dragging |
| Projection and globe approach (orthographic drag, fly-to path, horizon handling, view fitting) | Adapted from the project author's own attacks viewer, `attacks.danteb.com` | Same author as this repository | https://attacks.danteb.com |

The land outline is simplified from the Natural Earth data (GeoJSON mirror: https://raw.githubusercontent.com/nvkelso/natural-earth-vector/master/geojson/ne_110m_land.geojson) by `frontend/scripts/build-land.py`; rerun it to regenerate the file. It is stored as plain longitude/latitude (zigzag varint deltas in tenths of a degree, about 10 KB) so every projection, including the globe, can draw it with `d3-geo`. Natural Earth asks for no attribution; it is credited here as a courtesy.

`d3-geo` and the versor technique are ISC licensed:

> Copyright 2010-2026 Mike Bostock
>
> Permission to use, copy, modify, and/or distribute this software for any purpose with or without fee is hereby granted, provided that the above copyright notice and this permission notice appear in all copies.
>
> THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES WITH REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR ANY SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THIS SOFTWARE.

The map projections (Classic, Mercator, Equal Earth, Globe) are display-only: they change how the 48 cities are drawn, never the rules or the online protocol.

Everything else on the board is original and covered by the repository license: the ocean and graticule layers, route curves, city nodes, cube, pawn and research-station glyphs (`frontend/src/lib/components/fx/`), the effect timelines and banners (`frontend/src/lib/fx/`), and the end-of-game emblems and rays in `GameOver.svelte`. They use no images, sprites, audio or animation libraries.
