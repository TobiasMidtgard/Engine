#!/usr/bin/env python3
"""vantress-eaves.py [parts folder] > games/editor/src/vantress_eaves.rs

Where a rain chain can hang from the eaves of each Vantress house model, and which eaves are
straight enough to carry a gutter: the table the city script hangs its rain gear from.

Each side of a model is walked in steps of a decimeter. At a step the eave is the furthest
point out between 2.2 m and 6.6 m up; it will do where nothing of the model is under it down
to the ground, and where the wall at the height of a barrel stands 0.12 to 1.6 m behind it.
Points within a meter of a corner of the house are kept (doors stand further in), two to a
corner at the most, and the ends of every straight level run of eave of 1.8 m or more, which
gets a gutter. The models are not in git (see vantress-roofs.py, whose reader this uses).
"""
import importlib.util
import sys
from pathlib import Path

import numpy as np

spec = importlib.util.spec_from_file_location(
    'vantress_roofs', Path(__file__).with_name('vantress-roofs.py'))
roofs = importlib.util.module_from_spec(spec)
spec.loader.exec_module(roofs)

STEP = 0.1
# Out of the wall along +x, -x, +z, -z.
SIDES = [(0, 1), (0, -1), (2, 1), (2, -1)]


def walk(pts, side):
    """The eave along one side: (station, out, up, gap) per step, None where none will do."""
    axis, sign = SIDES[side]
    out, along, up = pts[:, axis] * sign, pts[:, 2 - axis], pts[:, 1]
    order = np.argsort(along)
    out, along, up = out[order], along[order], up[order]
    wall = (up > 0.3) & (up < 1.6)
    lo, hi = np.percentile(along[wall], 1), np.percentile(along[wall], 99)

    def near(s, d):
        a, b = np.searchsorted(along, [s - d, s + d])
        return out[a:b], up[a:b]
    steps = []
    for s in np.arange(lo, hi + 0.01, STEP):
        o, y = near(s, 0.05)
        high = (y > 2.2) & (y < 6.6)
        if not high.any():
            steps.append((s, None))
            continue
        edge = o[high].max()
        level = y[high & (o > edge - 0.05)].min()
        o, y = near(s, 0.12)
        if ((np.abs(o - edge) < 0.09) & (y < level - 0.12) & (y > 0.05)).any():
            steps.append((s, None))
            continue
        o, y = near(s, 0.33)
        low = (y > 0.05) & (y < 0.85)
        gap = edge - o[low].max() if low.any() else 9.0
        steps.append((s, (edge, level, gap) if 0.12 <= gap <= 1.6 else None))
    return steps, lo, hi


def straight(steps):
    """Runs of steps whose eave lies on one level line: (first, last) indices."""
    runs, i = [], 0
    while i < len(steps):
        if steps[i][1] is None:
            i += 1
            continue
        j = i
        while j + 1 < len(steps) and steps[j + 1][1] is not None:
            got = np.array([(s, e[0], e[1]) for s, e in steps[i:j + 2]])
            if len(got) > 2:
                a = np.polyfit(got[:, 0], got[:, 1], 1)
                b = np.polyfit(got[:, 0], got[:, 2], 1)
                off = np.abs(np.polyval(a, got[:, 0]) - got[:, 1]).max()
                bent = np.abs(np.polyval(b, got[:, 0]) - got[:, 2]).max()
                if off > 0.1 or bent > 0.16 or abs(a[0]) > 0.05 or abs(b[0]) > 0.06:
                    break
            j += 1
        if steps[j][0] - steps[i][0] >= 1.8:
            runs.append((i, j))
        i = j + 1
    return runs


def hooks(path):
    pts = roofs.surface(path, 0.05)
    out = []
    for side in range(4):
        steps, lo, hi = walk(pts, side)
        carried = set()
        for i, j in straight(steps):
            got = np.array([e for _, e in steps[i:j + 1]])
            edge, level = np.median(got[:, 0]), got[:, 1].min()
            long = steps[j][0] - steps[i][0] - 0.1
            for k, way in ((i, 1.0), (j, -1.0)):
                s, e = steps[k]
                out.append((side, s, edge, level, e[2], way * long))
            carried.update(range(i, j + 1))
        for corner, far in ((lo, 1), (hi, -1)):
            best = [
                (abs(s - corner - far * 0.45), s, e) for k, (s, e) in enumerate(steps)
                if e and k not in carried and abs(s - corner) <= 1.0
            ]
            taken = []
            for _, s, e in sorted(best, key=lambda t: t[0]):
                if len(taken) < 2 and all(abs(s - t) > 0.35 for t in taken):
                    taken.append(s)
                    out.append((side, s, e[0], e[1], e[2], 0.0))
    return out


def main():
    parts = Path(sys.argv[1] if len(sys.argv) > 1 else 'assets/fetched/city/vantress/parts1k')
    print('//! Where a rain chain can hang from each Vantress house model\'s eaves.')
    print('//!')
    print('//! Written by `scripts/vantress-eaves.py` from the models: do not edit by hand.')
    print()
    print('/// A point on an eave\'s edge with nothing under it: the side of the house it is on')
    print('/// (0 to 3: out of the wall is +x, -x, +z, -z), its place along that side, how far out')
    print('/// it is and how high (all in the model\'s own meters), how far the wall is behind it at')
    print('/// a barrel\'s height, and the length of the straight eave that starts there (toward + or')
    print('/// - along the side; 0: too crooked for a gutter).')
    print('pub type Hook = (u8, f32, f32, f32, f32, f32);')
    print()
    print('#[rustfmt::skip]')
    print('// (Some come out at 3.14 m.)')
    print('#[allow(clippy::approx_constant)]')
    print('pub const EAVES: &[(&str, &[Hook])] = &[')
    for name in roofs.HOUSES:
        found = hooks(parts / f'{name}.glb')
        print(f'    ("{name}", &[')
        for side, s, edge, level, gap, long in found:
            print(f'        ({side}, {s:.2f}, {edge:.2f}, {level:.2f}, {gap:.2f}, {long:.2f}),')
        print('    ]),')
    print('];')


if __name__ == '__main__':
    main()
