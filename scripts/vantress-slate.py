#!/usr/bin/env python3
"""vantress-slate.py <parts folder> <new folder> [house ...]

Grades the generated house models of Vantress the way the picture of the whole city has them:
roofs of blue-grey slate instead of olive ones, walls of darker, browner timber, and a warm light in
every window that is painted lit. The new folder gets a copy of every model (`VANTRESS_PARTS`
names it); only the houses' colour and glow maps differ, their meshes are the same.

A texel is roof where the mesh that wears it faces up in the upper part of the house. The
models are not in git: run it where a bake has put them (assets/fetched/city/vantress).
"""
import io
import json
import shutil
import struct
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageFilter

# How much of its light each house's walls keep (red, green, blue). The rich ward's stone stays
# pale; poor timber is dark with tar and smoke.
TIMBER = (0.74, 0.66, 0.6)
STONE = (0.7, 0.67, 0.65)
# The prison is a grey block of wet stone, the halls are old and smoke-stained: they came out
# of the generator nearly white, and shone out of the city at dusk.
PRISON, HALL = (0.46, 0.43, 0.42), (0.56, 0.49, 0.42)
HOUSES = {
    'fisher_hut': TIMBER, 'house_crooked': TIMBER, 'house_narrow': TIMBER,
    'lodging_house': TIMBER, 'row_houses': TIMBER, 'shop_house': TIMBER, 'tavern': TIMBER,
    'tenement': TIMBER, 'warehouse': TIMBER, 'workshop': TIMBER, 'town_house': (0.8, 0.74, 0.7),
    'mansion': STONE, 'villa': STONE,
    'prison': PRISON, 'gilded_ledger': HALL, 'hall_of_seals': HALL,
}
# Slate: what a roof's brightness is turned into, and how far.
SLATE, SLATED = np.array([0.72, 0.9, 1.22], np.float32), 0.82
# How bright a lit window is, in thousands of candela a square meter: a room by lamplight. By
# day it is lost in the daylight.
LIT = 0.05


def read_glb(path):
    data = Path(path).read_bytes()
    n = struct.unpack_from('<I', data, 12)[0]
    js = json.loads(data[20:20 + n])
    start = 20 + n
    m = struct.unpack_from('<I', data, start)[0]
    return js, data[start + 8:start + 8 + m]


def write_glb(path, js, views):
    """`views`: the bytes of every buffer view, in order."""
    blob = bytearray()
    for view, data in zip(js['bufferViews'], views):
        blob += b'\0' * (-len(blob) % 4)
        view['byteOffset'], view['byteLength'], view['buffer'] = len(blob), len(data), 0
        blob += data
    blob += b'\0' * (-len(blob) % 4)
    js['buffers'] = [{'byteLength': len(blob)}]
    head = json.dumps(js, separators=(',', ':')).encode()
    head += b' ' * (-len(head) % 4)
    whole = 12 + 8 + len(head) + 8 + len(blob)
    with open(path, 'wb') as f:
        f.write(struct.pack('<III', 0x46546C67, 2, whole))
        f.write(struct.pack('<II', len(head), 0x4E4F534A) + head)
        f.write(struct.pack('<II', len(blob), 0x004E4942) + blob)


def accessor(js, views, index, width):
    a = js['accessors'][index]
    kind = {5123: np.uint16, 5125: np.uint32, 5126: np.float32}[a['componentType']]
    v = np.frombuffer(views[a['bufferView']], kind, a['count'] * width, a.get('byteOffset', 0))
    return v.reshape(-1, width)


def linear(c):
    c = c.astype(np.float32) / 255.0
    return np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)


def srgb(c):
    c = np.clip(c, 0.0, 1.0)
    c = np.where(c <= 0.0031308, c * 12.92, 1.055 * c ** (1 / 2.4) - 0.055)
    return (c * 255.0 + 0.5).astype(np.uint8)


def roof_mask(js, views, size):
    """How much of each texel is roof, 0 to 1."""
    w, h = size
    votes = np.zeros((2, h * w), np.float32)
    dice = np.random.default_rng(7)
    parts = []
    for prim in (p for m in js['meshes'] for p in m['primitives']):
        at = prim['attributes']
        pos, nor = (accessor(js, views, at[k], 3) for k in ('POSITION', 'NORMAL'))
        uv = accessor(js, views, at['TEXCOORD_0'], 2)
        tri = accessor(js, views, prim['indices'], 1).reshape(-1, 3).astype(np.int64)
        parts.append((pos[tri], nor[tri], uv[tri]))
    high = max(p[..., 1].max() for p, _, _ in parts)
    for p, n, uv in parts:
        # Points at a density of about two a texel over every triangle's patch of the map.
        t = uv * (w, h)
        e, f = t[:, 1] - t[:, 0], t[:, 2] - t[:, 0]
        area = np.abs(e[:, 0] * f[:, 1] - e[:, 1] * f[:, 0]) * 0.5
        i = np.repeat(np.arange(len(t)), np.ceil(area * 2.0).astype(int) + 1)
        r = dice.random((len(i), 2), np.float32)
        over = r.sum(axis=1) > 1.0
        r[over] = 1.0 - r[over]
        by = np.stack([1.0 - r.sum(axis=1), r[:, 0], r[:, 1]], axis=1)[:, :, None]
        at = (t[i] * by).sum(axis=1).astype(int) % (w, h)
        up = (n[i, :, 1:2] * by).sum(axis=1)[:, 0]
        y = (p[i, :, 1:2] * by).sum(axis=1)[:, 0]
        roof = (up > 0.3) & (y > high * 0.3)
        texel = at[:, 1] * w + at[:, 0]
        for k, sel in enumerate((roof, ~roof)):
            votes[k] += np.bincount(texel[sel], minlength=h * w)
    seen = votes.sum(axis=0)
    mask = np.where(seen > 0, votes[0] / np.maximum(seen, 1), 0.0).reshape(h, w)
    # The map's gutters take the colour of the patch beside them.
    grey = Image.fromarray((mask * 255).astype(np.uint8))
    wide = np.asarray(grey.filter(ImageFilter.MaxFilter(5)), np.float32) / 255.0
    mask = np.where(seen.reshape(h, w) > 0, mask, wide)
    soft = Image.fromarray((mask * 255).astype(np.uint8)).filter(ImageFilter.GaussianBlur(0.8))
    return np.asarray(soft, np.float32)[..., None] / 255.0


def windows(picture, roof):
    """The glow map of a house: the warm, bright panes of its colour map."""
    c = np.asarray(picture).astype(np.float32)
    warm = np.clip((c[..., 0] - 150) / 40, 0, 1) * np.clip((c[..., 0] - c[..., 2] - 88) / 25, 0, 1)
    warm *= c[..., 1] > c[..., 2] + 15
    # (A pane is a patch of them; a single bright texel is the edge of a plank.)
    patch = Image.fromarray((warm * 255).astype(np.uint8))
    patch = patch.filter(ImageFilter.MinFilter(3)).filter(ImageFilter.MaxFilter(5))
    warm = np.minimum(warm, np.asarray(patch, np.float32) / 255.0 * 2.0)
    return Image.fromarray((c * warm[..., None] * (1.0 - roof)).astype(np.uint8))


def grade(path, out, walls):
    js, blob = read_glb(path)
    views = [blob[v.get('byteOffset', 0):v.get('byteOffset', 0) + v['byteLength']]
             for v in js['bufferViews']]
    done = set()
    for material in js['materials']:
        base = material['pbrMetallicRoughness'].get('baseColorTexture')
        if base is None:
            continue
        texture = js['textures'][base['index']]
        source = texture.get('source')
        if source is None:
            source = texture['extensions']['EXT_texture_webp']['source']
        if source in done:
            continue
        done.add(source)
        image = js['images'][source]
        picture = Image.open(io.BytesIO(views[image['bufferView']])).convert('RGB')
        c = linear(np.asarray(picture))
        light = (c @ np.array([0.2126, 0.7152, 0.0722], np.float32))[..., None]
        roof = roof_mask(js, views, picture.size)
        # (Rust and tiles stay red: only what is grey or mossy turns to slate.)
        red = np.clip((c[..., :1] / np.maximum(c[..., 1:2], 1e-4) - 1.25) / 0.45, 0.0, 1.0)
        slate = c + (light * SLATE - c) * SLATED * (1.0 - 0.8 * red)
        c = c * np.array(walls, np.float32) * (1.0 - roof) + slate * roof
        data = io.BytesIO()
        Image.fromarray(srgb(c)).save(data, 'JPEG', quality=93, subsampling=0)
        views[image['bufferView']], image['mimeType'] = data.getvalue(), 'image/jpeg'
        texture['source'] = source
        texture.pop('extensions', None)
        if 'emissiveTexture' not in material:
            data = io.BytesIO()
            windows(picture, roof).save(data, 'JPEG', quality=90)
            js['bufferViews'].append({'buffer': 0})
            views.append(data.getvalue())
            js['images'].append({'bufferView': len(views) - 1, 'mimeType': 'image/jpeg'})
            glow = {k: v for k, v in texture.items() if k != 'name'}
            js['textures'].append({**glow, 'source': len(js['images']) - 1})
            material['emissiveTexture'] = {'index': len(js['textures']) - 1}
            material['emissiveFactor'] = [1.0, 1.0, 1.0]
        material.setdefault('extensions', {})['KHR_materials_emissive_strength'] = {
            'emissiveStrength': LIT}
        used = js.setdefault('extensionsUsed', [])
        if 'KHR_materials_emissive_strength' not in used:
            used.append('KHR_materials_emissive_strength')
    write_glb(out, js, views)


def main():
    parts, out = Path(sys.argv[1]), Path(sys.argv[2])
    only = set(sys.argv[3:])
    out.mkdir(parents=True, exist_ok=True)
    for path in sorted(parts.glob('*.glb')):
        walls = HOUSES.get(path.stem)
        if only and path.stem not in only:
            continue
        if walls is None:
            shutil.copyfile(path, out / path.name)
        else:
            grade(path, out / path.name, walls)
        print(path.stem, 'copied' if walls is None else 'graded')


if __name__ == '__main__':
    main()
