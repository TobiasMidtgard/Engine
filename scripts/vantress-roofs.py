#!/usr/bin/env python3
"""vantress-roofs.py [parts folder] > games/editor/src/vantress_roofs.rs

How high the roof of each Vantress house model is, seen from straight above: the table the
city script plans its roof road from (planks from roof to roof, ladders up to the eaves).

A model is sampled on a fine grid (a decimeter) from above, the highest point of its mesh in
each square. Chimneys, finials and poles are found (a square that stands 0.9 m over the
middle value of the 1.5 m around it), then the grid is gathered into 16 by 16 cells over the
model's footprint, each the middle height of its squares, in decimeters. A cell is 0 where
there is nowhere to stand: the model has nothing under the sky there, or a chimney takes up a
quarter of it. The models are not in git: run it where
`cargo run -p xtask -- fetch-assets` or a bake has put them (assets/fetched/city/vantress/
parts1k has the same meshes as parts).
"""
import json
import struct
import sys
import warnings
from pathlib import Path

import numpy as np

HOUSES = [
    'fisher_hut', 'house_crooked', 'house_narrow', 'lodging_house', 'mansion', 'row_houses',
    'shop_house', 'tavern', 'tenement', 'town_house', 'villa', 'warehouse', 'workshop',
]
CELLS = 16
FINE = 0.1


def read_glb(path):
    data = Path(path).read_bytes()
    n = struct.unpack_from('<I', data, 12)[0]
    js = json.loads(data[20:20 + n])
    start = 20 + n
    m = struct.unpack_from('<I', data, start)[0]
    return js, data[start + 8:start + 8 + m]


def accessor(js, blob, index, dtype, width):
    a = js['accessors'][index]
    v = js['bufferViews'][a['bufferView']]
    start = v.get('byteOffset', 0) + a.get('byteOffset', 0)
    return np.frombuffer(blob, dtype, a['count'] * width, start).reshape(-1, width)


def surface(path, step):
    """Points on the model's triangles, no further apart than `step`."""
    js, blob = read_glb(path)
    out = []
    for mesh in js['meshes']:
        for prim in mesh['primitives']:
            pos = accessor(js, blob, prim['attributes']['POSITION'], np.float32, 3)
            kind = {5123: np.uint16, 5125: np.uint32}[
                js['accessors'][prim['indices']]['componentType']]
            tri = accessor(js, blob, prim['indices'], kind, 1).reshape(-1, 3)
            p = pos[tri].astype(np.float64)
            out.append(p.reshape(-1, 3))
            edge = np.maximum.reduce([
                np.linalg.norm(p[:, 1] - p[:, 0], axis=1),
                np.linalg.norm(p[:, 2] - p[:, 0], axis=1),
                np.linalg.norm(p[:, 2] - p[:, 1], axis=1),
            ])
            parts = np.ceil(edge / step).astype(int)
            for k in np.unique(parts[parts > 1]):
                sel = p[parts == k]
                i, j = np.meshgrid(np.arange(k + 1), np.arange(k + 1), indexing='ij')
                inside = i + j <= k
                u, w = (i[inside] / k)[None, :, None], (j[inside] / k)[None, :, None]
                s = sel[:, None, 0] * (1 - u - w) + sel[:, None, 1] * u + sel[:, None, 2] * w
                out.append(s.reshape(-1, 3))
    return np.concatenate(out)


def without_chimneys(top):
    """The fine grid with whatever stands 0.9 m over the 1.5 m around it taken down, and
    which squares those were."""
    k = int(round(0.75 / FINE))
    pad = np.pad(top, k, constant_values=np.nan)
    windows = np.lib.stride_tricks.sliding_window_view(pad, (2 * k + 1, 2 * k + 1))
    with warnings.catch_warnings():
        # (A square with nothing round it has no middle value: it stays empty.)
        warnings.simplefilter('ignore', RuntimeWarning)
        around = np.nanmedian(windows.reshape(*top.shape, -1), axis=2)
    stack = top > around + 0.9
    return np.where(stack, around, top), stack


def roof(path):
    """The model's footprint (x0, z0, x1, z1) and its 16 by 16 heights in decimeters."""
    pts = surface(path, FINE * 0.7)
    lo, hi = pts.min(axis=0), pts.max(axis=0)
    nx = int(np.ceil((hi[0] - lo[0]) / FINE))
    nz = int(np.ceil((hi[2] - lo[2]) / FINE))
    ix = np.minimum(((pts[:, 0] - lo[0]) / FINE).astype(int), nx - 1)
    iz = np.minimum(((pts[:, 2] - lo[2]) / FINE).astype(int), nz - 1)
    top = np.full((nz, nx), -np.inf)
    np.maximum.at(top, (iz, ix), pts[:, 1])
    top[np.isinf(top)] = np.nan
    top, stack = without_chimneys(top)
    cells = np.zeros((CELLS, CELLS), int)
    for cz in range(CELLS):
        for cx in range(CELLS):
            rows = slice(cz * nz // CELLS, (cz + 1) * nz // CELLS)
            cols = slice(cx * nx // CELLS, (cx + 1) * nx // CELLS)
            block = top[rows, cols]
            have = block[~np.isnan(block)]
            if have.size * 4 >= block.size and stack[rows, cols].sum() * 4 < block.size:
                cells[cz, cx] = int(round(float(np.median(have)) * 10.0))
    return (lo[0], lo[2], hi[0], hi[2]), np.clip(cells, 0, 255)


def main():
    parts = Path(sys.argv[1] if len(sys.argv) > 1 else 'assets/fetched/city/vantress/parts1k')
    print('//! How high each Vantress house model\'s roof is, seen from straight above.')
    print('//!')
    print('//! Written by `scripts/vantress-roofs.py` from the models: do not edit by hand.')
    print()
    print('/// The roofs are sampled in this many cells each way.')
    print(f'pub const CELLS: usize = {CELLS};')
    print()
    print('/// A house model\'s name, its footprint in its own meters (x0, z0, x1, z1) and the')
    print('/// height of its roof in decimeters in each cell, from -z to +z in rows from -x')
    print('/// to +x: 0 where there is nowhere to stand (nothing under the sky, or a chimney).')
    print('pub type Roof = (&\'static str, [f32; 4], [u8; CELLS * CELLS]);')
    print()
    print('#[rustfmt::skip]')
    print('pub const ROOFS: &[Roof] = &[')
    for name in HOUSES:
        box, cells = roof(parts / f'{name}.glb')
        print(f'    ("{name}", [{box[0]:.2f}, {box[1]:.2f}, {box[2]:.2f}, {box[3]:.2f}], [')
        for row in cells:
            print('        ' + ' '.join(f'{h},' for h in row))
        print('    ]),')
    print('];')


if __name__ == '__main__':
    main()
