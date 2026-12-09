"""Regenerates src/lib/map/land-data.ts: simplified land outlines in longitude/latitude.

Source: Natural Earth 1:110m "Land" (public domain), https://www.naturalearthdata.com/
Run from frontend/:  uv run --no-project python scripts/build-land.py [path/to/ne_110m_land.geojson]

The outlines are kept as plain lon/lat so every map projection (and the globe) can draw them with
d3-geo. Rings are simplified, wound the way d3-geo expects (exterior rings clockwise, holes
counter-clockwise) and written as one string of zigzag varint deltas in tenths of a degree:
 - polygons are separated by "|", rings inside a polygon by ".";
 - a ring is a list of (dlon, dlat) pairs, the running position carries over between rings;
 - the closing point is left out (the decoder closes each ring);
 - one number is a run of characters from ALPHABET, 5 bits each, least significant first; the
   characters from index 32 on say "more follows".
"""

import json
import math
import sys
import urllib.request
from pathlib import Path

SOURCE = "https://raw.githubusercontent.com/nvkelso/natural-earth-vector/master/geojson/ne_110m_land.geojson"

UNIT = 0.1  # degrees per integer step
EPSILON = 0.07  # simplification tolerance in degrees
MIN_AREA = 0.45  # drop islands and lakes smaller than this (square degrees)

ALPHABET = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_"
assert len(ALPHABET) == 64


def simplify(points, eps):
    if len(points) < 4:
        return points
    keep = [False] * len(points)
    keep[0] = keep[-1] = True
    stack = [(0, len(points) - 1)]
    while stack:
        a, b = stack.pop()
        ax, ay = points[a]
        bx, by = points[b]
        dx, dy = bx - ax, by - ay
        norm = math.hypot(dx, dy) or 1e-9
        far, far_i = 0.0, -1
        for i in range(a + 1, b):
            px, py = points[i]
            d = abs(dy * (px - ax) - dx * (py - ay)) / norm
            if d > far:
                far, far_i = d, i
        if far > eps and far_i != -1:
            keep[far_i] = True
            stack.append((a, far_i))
            stack.append((far_i, b))
    return [p for p, k in zip(points, keep) if k]


def simplify_ring(points, eps):
    """Simplify a closed ring (first point repeated at the end); returns it open."""
    if len(points) > 1 and points[0] == points[-1]:
        points = points[:-1]
    if len(points) < 4:
        return points
    far = max(range(len(points)), key=lambda i: math.hypot(points[i][0] - points[0][0], points[i][1] - points[0][1]))
    first = simplify(points[: far + 1], eps)
    second = simplify(points[far:] + [points[0]], eps)
    return first[:-1] + second[:-1]


def signed_area(points):
    """Shoelace area in the lon/lat plane: positive when counter-clockwise."""
    return sum(points[i - 1][0] * p[1] - p[0] * points[i - 1][1] for i, p in enumerate(points)) / 2


def polygons_of(geometry):
    if geometry["type"] == "Polygon":
        yield geometry["coordinates"]
    elif geometry["type"] == "MultiPolygon":
        yield from geometry["coordinates"]


def zigzag(n):
    return (n << 1) if n >= 0 else ((-n << 1) - 1)


def varint(n):
    n = zigzag(n)
    out = []
    while True:
        chunk = n & 31
        n >>= 5
        if n:
            out.append(ALPHABET[chunk + 32])
        else:
            out.append(ALPHABET[chunk])
            return "".join(out)


def to_units(points):
    return [(round(lon / UNIT), round(lat / UNIT)) for lon, lat in points]


def main():
    if len(sys.argv) > 1:
        data = json.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))
    else:
        with urllib.request.urlopen(SOURCE) as resp:
            data = json.load(resp)

    polygons = []
    total = 0
    for feature in data["features"]:
        for poly in polygons_of(feature["geometry"]):
            rings = []
            for index, ring in enumerate(poly):
                pts = simplify_ring([(lon, lat) for lon, lat in ring], EPSILON)
                if len(pts) < 3 or abs(signed_area(pts)) < MIN_AREA:
                    if index == 0:
                        break  # a tiny island: skip it together with its holes
                    continue
                clockwise_wanted = index == 0
                if (signed_area(pts) < 0) != clockwise_wanted:
                    pts.reverse()
                units = to_units(pts)
                # Rounding can collapse neighbours; drop repeats.
                dedup = [units[0]]
                for u in units[1:]:
                    if u != dedup[-1]:
                        dedup.append(u)
                if len(dedup) > 1 and dedup[0] == dedup[-1]:
                    dedup.pop()
                if len(dedup) < 3:
                    continue
                rings.append(dedup)
                total += len(dedup)
            if rings and len(rings[0]) >= 3:
                polygons.append(rings)

    x = y = 0
    encoded = []
    for rings in polygons:
        parts = []
        for ring in rings:
            chars = []
            for lon, lat in ring:
                chars.append(varint(lon - x))
                chars.append(varint(lat - y))
                x, y = lon, lat
            parts.append("".join(chars))
        encoded.append(".".join(parts))
    text = "|".join(encoded)

    out = Path(__file__).resolve().parent.parent / "src" / "lib" / "map" / "land-data.ts"
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(
        "// @generated by scripts/build-land.py from Natural Earth 1:110m land (public domain).\n"
        "// Longitude/latitude outlines, see the script for the encoding. Do not edit by hand.\n\n"
        f"export const LAND_UNIT = {UNIT};\n\n"
        f"export const LAND_ENCODED =\n\t'{text}';\n",
        encoding="utf-8",
        newline="\n",
    )
    print(f"{len(polygons)} polygons, {total} points, {len(text)} bytes -> {out}")


if __name__ == "__main__":
    main()
