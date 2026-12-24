#!/usr/bin/env python3
"""Draws the gilt HUD's art as SVG (crates/ui/assets): the hooded portrait, the portrait's
gold frame, the round map's ring, the compass marker and the shaded gold glyphs.

    python3 crates/ui/assets/make_gilt.py [out_root]

`out_root` defaults to this folder; files go to `portraits/` and `icons/` under it. The
pictures are drawn here rather than by hand so the metal (one set of gradients) and the
proportions stay the same across pieces. resvg draws them: gradients and blur filters only.
"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))


def svg(view, body, defs=""):
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {view} {view}">\n'
        f"<defs>\n{defs}\n</defs>\n{body}\n</svg>\n"
    )


def blur(name, dev):
    return (
        f'<filter id="{name}" x="-50%" y="-50%" width="200%" height="200%">'
        f'<feGaussianBlur stdDeviation="{dev}"/></filter>'
    )


# ------------------------------------------------------------------------------ portrait


def portrait_hood():
    """A hooded, masked ranger in three-quarter light from the right: painted in soft
    layers (cloth, shadow, skin, eyes), dark enough to sit in the gold diamond."""
    defs = "\n".join(
        [
            blur("b1", 0.8),
            blur("b2", 1.8),
            blur("b3", 3.2),
            blur("b6", 6),
            blur("b12", 12),
            # Grain: fine speckle and a broad mottling, as paint on canvas.
            '<filter id="grain" x="0" y="0" width="100%" height="100%">'
            '<feTurbulence type="fractalNoise" baseFrequency="0.85" numOctaves="2" seed="7"/>'
            '<feColorMatrix values="0 0 0 0 0.62  0 0 0 0 0.55  0 0 0 0 0.46  0.9 0 0 0 -0.36"/>'
            "</filter>",
            '<filter id="mottle" x="0" y="0" width="100%" height="100%">'
            '<feTurbulence type="fractalNoise" baseFrequency="0.035" numOctaves="3" seed="11"/>'
            '<feColorMatrix values="0 0 0 0 0  0 0 0 0 0  0 0 0 0 0  1.6 0 0 0 -0.62"/>'
            "</filter>",
            '<radialGradient id="bg" cx="0.70" cy="0.30" r="0.85">'
            '<stop offset="0" stop-color="#4a4034"/><stop offset="0.35" stop-color="#231f1b"/>'
            '<stop offset="0.75" stop-color="#14110f"/><stop offset="1" stop-color="#080706"/>'
            "</radialGradient>",
            '<linearGradient id="hood" x1="0.85" y1="0.05" x2="0.2" y2="0.95">'
            '<stop offset="0" stop-color="#928c83"/><stop offset="0.26" stop-color="#55504a"/>'
            '<stop offset="0.65" stop-color="#1b1816"/><stop offset="1" stop-color="#0b0a09"/>'
            "</linearGradient>",
            '<linearGradient id="cloak" x1="0.8" y1="0" x2="0.3" y2="1">'
            '<stop offset="0" stop-color="#3b3631"/><stop offset="0.5" stop-color="#1a1715"/>'
            '<stop offset="1" stop-color="#090807"/></linearGradient>',
            '<radialGradient id="cave" cx="0.62" cy="0.42" r="0.7">'
            '<stop offset="0" stop-color="#1a1513"/><stop offset="0.6" stop-color="#0b0908"/>'
            '<stop offset="1" stop-color="#040303"/></radialGradient>',
            '<linearGradient id="skin" x1="0" y1="0" x2="1" y2="0">'
            '<stop offset="0" stop-color="#4a2c20"/><stop offset="0.3" stop-color="#93654a"/>'
            '<stop offset="0.6" stop-color="#c9966f"/><stop offset="0.86" stop-color="#e9bb92"/>'
            '<stop offset="1" stop-color="#9a6c52"/></linearGradient>',
            '<linearGradient id="brow_shade" x1="0" y1="0" x2="0" y2="1">'
            '<stop offset="0" stop-color="#050404" stop-opacity="0.98"/>'
            '<stop offset="0.55" stop-color="#0c0807" stop-opacity="0.86"/>'
            '<stop offset="1" stop-color="#2a1a14" stop-opacity="0"/></linearGradient>',
            '<linearGradient id="mask" x1="0.9" y1="0" x2="0.15" y2="1">'
            '<stop offset="0" stop-color="#46423e"/><stop offset="0.35" stop-color="#2a2725"/>'
            '<stop offset="0.75" stop-color="#151312"/><stop offset="1" stop-color="#0a0909"/>'
            "</linearGradient>",
            '<radialGradient id="iris" cx="0.5" cy="0.62" r="0.6">'
            '<stop offset="0" stop-color="#c8944a"/><stop offset="0.55" stop-color="#70481f"/>'
            '<stop offset="1" stop-color="#2c1b0c"/></radialGradient>',
            '<radialGradient id="vig" cx="0.55" cy="0.48" r="0.62">'
            '<stop offset="0.55" stop-color="#000" stop-opacity="0"/>'
            '<stop offset="1" stop-color="#000" stop-opacity="0.72"/></radialGradient>',
            '<clipPath id="face"><path d="M108 124 C107 98 122 80 144 80 C166 80 179 98 178 124 '
            'C177 152 166 178 146 192 C126 180 109 152 108 124 Z"/></clipPath>',
            '<clipPath id="eye_l"><path d="M115.5 123 Q125.5 117.2 137 122 Q127 126.4 115.5 123 Z"/></clipPath>',
            '<clipPath id="eye_r"><path d="M151.8 122 Q162 117.2 171.8 122.6 Q162.4 126.4 151.8 122 Z"/></clipPath>',
        ]
    )
    hood_out = (
        "M30 256 C30 206 38 156 56 114 C72 72 100 34 136 27 C174 22 204 50 214 94 "
        "C222 134 220 184 232 256 Z"
    )
    hood_in = (
        "M92 256 C84 206 82 152 92 114 C102 80 126 60 150 62 C178 64 194 90 196 126 "
        "C198 164 188 204 194 256 Z"
    )
    body = f"""
<rect width="256" height="256" fill="url(#bg)"/>
<ellipse cx="200" cy="70" rx="70" ry="70" fill="#c89a58" opacity="0.34" filter="url(#b12)"/>
<g transform="translate(128 140) scale(1.3) translate(-145 -134)">
<!-- cloak and shoulders -->
<path d="M0 256 C6 224 30 204 66 196 L196 194 C226 202 248 222 256 256 Z" fill="url(#cloak)"/>
<path d="M186 198 C214 204 238 222 250 250" fill="none" stroke="#b8a07a" stroke-width="2.2" opacity="0.32" filter="url(#b2)"/>
<path d="M22 240 C40 218 60 206 84 202" fill="none" stroke="#6d665e" stroke-width="3" opacity="0.25" filter="url(#b3)"/>
<!-- hood: the outer cloth, its folds, the light on its right shoulder -->
<path d="{hood_out}" fill="url(#hood)"/>
<path d="M60 250 C52 200 58 150 76 112 C92 78 114 52 138 42" fill="none" stroke="#050404" stroke-width="20" opacity="0.7" filter="url(#b6)"/>
<path d="M70 236 C62 190 70 140 90 104 C104 78 122 60 142 52" fill="none" stroke="#8a8278" stroke-width="3" opacity="0.30" filter="url(#b2)"/>
<path d="M48 250 C44 204 50 160 64 124" fill="none" stroke="#756e65" stroke-width="2.4" opacity="0.22" filter="url(#b2)"/>
<path d="M104 46 C120 34 140 30 158 34" fill="none" stroke="#9a9186" stroke-width="3" opacity="0.30" filter="url(#b3)"/>
<path d="M150 29 C180 32 202 58 211 96 C218 134 217 180 226 240" fill="none" stroke="#f0d8ac" stroke-width="2.4" opacity="0.8" filter="url(#b1)"/>
<path d="M168 40 C194 54 206 86 210 120 C213 160 212 196 218 244" fill="none" stroke="#d8c4a2" stroke-width="9" opacity="0.26" filter="url(#b6)"/>
<path d="M206 130 C210 170 208 210 214 250" fill="none" stroke="#0a0908" stroke-width="5" opacity="0.5" filter="url(#b3)"/>
<ellipse cx="192" cy="92" rx="13" ry="44" transform="rotate(-14 192 92)" fill="#c4b8a6" opacity="0.42" filter="url(#b6)"/>
<path d="M118 40 C100 54 84 78 74 108" fill="none" stroke="#9a9084" stroke-width="5" opacity="0.22" filter="url(#b3)"/>
<path d="M96 60 C84 76 74 96 68 120" fill="none" stroke="#060505" stroke-width="4" opacity="0.5" filter="url(#b2)"/>
<path d="M150 30 C168 44 182 66 188 96" fill="none" stroke="#d9ccb6" stroke-width="2.2" opacity="0.5" filter="url(#b1)"/>
<path d="M176 52 C190 74 198 104 200 140" fill="none" stroke="#efe2c8" stroke-width="1.6" opacity="0.55" filter="url(#b1)"/>
<path d="M162 36 C176 54 186 78 190 108" fill="none" stroke="#0a0908" stroke-width="3" opacity="0.5" filter="url(#b2)"/>
<path d="M200 150 C204 180 204 214 210 250" fill="none" stroke="#bfb29c" stroke-width="2" opacity="0.4" filter="url(#b1)"/>
<path d="M136 27 C128 38 122 48 120 60" fill="none" stroke="#0a0908" stroke-width="3.4" opacity="0.6" filter="url(#b2)"/>
<path d="M140 28 C134 38 130 46 128 56" fill="none" stroke="#b5aa98" stroke-width="1.4" opacity="0.5" filter="url(#b1)"/>
<path d="M84 96 C74 124 70 160 72 200" fill="none" stroke="#7d756b" stroke-width="1.6" opacity="0.4" filter="url(#b1)"/>
<path d="M92 84 C80 112 76 150 78 196" fill="none" stroke="#060505" stroke-width="5" opacity="0.6" filter="url(#b3)"/>
<!-- the hood's opening and the dark inside it -->
<path d="{hood_in}" fill="url(#cave)"/>
<path d="{hood_in}" fill="none" stroke="#050404" stroke-width="10" opacity="0.8" filter="url(#b3)"/>
<!-- the hood's hem: a turned edge catching light, with a stitched band -->
<path d="M196 250 C190 204 199 164 197 126 C195 90 178 65 150 63 C132 62 116 72 105 88" fill="none" stroke="#a3988b" stroke-width="3.4" opacity="0.42" filter="url(#b2)"/>
<path d="M203 250 C197 204 205 164 203 124 C201 86 181 58 150 56 C130 55 112 66 100 84" fill="none" stroke="#5f584f" stroke-width="1.2" opacity="0.7" stroke-dasharray="2.2 2.6" stroke-opacity="0.5"/>
<path d="M102 90 C92 112 86 150 88 196 C89 220 92 240 94 254" fill="none" stroke="#5a534b" stroke-width="2.2" opacity="0.45" filter="url(#b1)"/>
<!-- neck and scarf under the mask -->
<path d="M106 186 C122 206 170 206 186 184 L194 256 L96 256 Z" fill="#100e0d"/>
<path d="M108 208 C128 222 166 222 188 206" fill="none" stroke="#57514a" stroke-width="2.4" opacity="0.4" filter="url(#b2)"/>
<path d="M108 232 C130 244 166 244 188 230" fill="none" stroke="#4a443e" stroke-width="2.4" opacity="0.32" filter="url(#b2)"/>
<!-- the face: skin lit from the right, the hood's shadow over the brow and the left cheek -->
<g clip-path="url(#face)">
<rect x="100" y="76" width="84" height="120" fill="url(#skin)"/>
<ellipse cx="166" cy="130" rx="12" ry="20" fill="#f1cba6" opacity="0.38" filter="url(#b6)"/>
<ellipse cx="110" cy="132" rx="24" ry="46" fill="#140b08" opacity="0.82" filter="url(#b6)"/>
<ellipse cx="170" cy="150" rx="8" ry="16" fill="#7a4c38" opacity="0.5" filter="url(#b3)"/>
<rect x="100" y="76" width="84" height="42" fill="url(#brow_shade)"/>
<!-- sockets -->
<ellipse cx="126" cy="120" rx="15" ry="8" fill="#2a1711" opacity="0.78" filter="url(#b3)"/>
<ellipse cx="162" cy="120" rx="13.5" ry="7.5" fill="#3a2218" opacity="0.66" filter="url(#b3)"/>
<!-- the nose's bridge: shade on the left, light down the ridge -->
<path d="M140 116 C138 124 138 132 139 142" fill="none" stroke="#3c241a" stroke-width="4" opacity="0.55" filter="url(#b2)"/>
<path d="M145.5 114 C146 122 146.5 130 147 140" fill="none" stroke="#f6d6b4" stroke-width="2.4" opacity="0.6" filter="url(#b1)"/>
<!-- under-eye planes -->
<path d="M116 129 Q127 134 138 129" fill="none" stroke="#5c3a2b" stroke-width="2.2" opacity="0.45" filter="url(#b1)"/>
<path d="M151 128.6 Q162 133.4 172 129" fill="none" stroke="#8a5d46" stroke-width="2" opacity="0.4" filter="url(#b1)"/>
</g>
<!-- eyes -->
<g clip-path="url(#eye_l)">
<rect x="112" y="112" width="28" height="18" fill="#7d7467"/>
<rect x="112" y="112" width="28" height="8" fill="#3a2a22" opacity="0.6" filter="url(#b1)"/>
<circle cx="127.2" cy="121" r="4.3" fill="url(#iris)"/>
<circle cx="127.2" cy="121" r="4.3" fill="none" stroke="#1a0f08" stroke-width="1"/>
<circle cx="127.2" cy="121" r="2.0" fill="#070504"/>
<circle cx="128.7" cy="119.6" r="0.8" fill="#fff6e6"/>
</g>
<g clip-path="url(#eye_r)">
<rect x="149" y="112" width="26" height="18" fill="#958b7c"/>
<rect x="149" y="112" width="26" height="8" fill="#3a2a22" opacity="0.55" filter="url(#b1)"/>
<circle cx="161.2" cy="121" r="4.1" fill="url(#iris)"/>
<circle cx="161.2" cy="121" r="4.1" fill="none" stroke="#1a0f08" stroke-width="1"/>
<circle cx="161.2" cy="121" r="1.9" fill="#070504"/>
<circle cx="162.7" cy="119.7" r="0.8" fill="#fff6e6"/>
</g>
<!-- lash lines, lids, brows -->
<path d="M114.6 123.2 Q125 116 137.8 121.8" fill="none" stroke="#0d0807" stroke-width="1.6" stroke-linecap="round"/>
<path d="M151 121.8 Q162 116 172.6 122.8" fill="none" stroke="#0d0807" stroke-width="1.5" stroke-linecap="round"/>
<path d="M116 124.4 Q127 128.2 137 123.2" fill="none" stroke="#3a231a" stroke-width="1" opacity="0.75"/>
<path d="M152 123 Q162.6 128 172 124" fill="none" stroke="#3a231a" stroke-width="1" opacity="0.7"/>
<path d="M116 117.6 Q125 112.4 136.6 117" fill="none" stroke="#3b241b" stroke-width="1.2" opacity="0.7"/>
<path d="M152.4 117 Q162 112.4 171.6 117.8" fill="none" stroke="#5a382a" stroke-width="1.2" opacity="0.6"/>
<path d="M110.5 112.4 C118 107.4 129 108.2 141 114.6 C130 111.4 121 110.6 110.5 112.4 Z" fill="#0f0a08" stroke="#0f0a08" stroke-width="0.7" stroke-linejoin="round"/>
<path d="M149 114.4 C159 108.2 169 107.6 176.4 112.8 C168 110.6 159.6 111 149 114.4 Z" fill="#17100c" stroke="#17100c" stroke-width="0.7" stroke-linejoin="round"/>
<!-- the hood's gloom over the whole face, deepest on the left; the eyes keep their glint -->
<g clip-path="url(#face)">
<rect x="100" y="76" width="84" height="120" fill="#130b08" opacity="0.30"/>
<ellipse cx="118" cy="124" rx="24" ry="40" fill="#0a0605" opacity="0.50" filter="url(#b6)"/>
</g>
<circle cx="128.7" cy="119.6" r="0.9" fill="#fff6e6"/>
<circle cx="162.7" cy="119.7" r="0.9" fill="#fff6e6"/>
<!-- hair: dark locks falling inside the hood, a few lit strands -->
<path d="M104 92 C116 74 138 66 158 70 C146 76 132 86 124 100 C118 110 114 122 112 136 C110 156 112 176 118 196 C106 182 98 160 98 136 C98 118 100 104 104 92 Z" fill="#0b0807"/>
<path d="M158 70 C172 74 184 86 188 104 C190 122 188 144 182 164 C182 144 180 124 174 108 C170 96 164 84 158 70 Z" fill="#0d0a08"/>
<path d="M122 82 C114 98 108 120 108 146" fill="none" stroke="#4a382c" stroke-width="1.3" opacity="0.6" filter="url(#b1)"/>
<path d="M130 76 C120 90 114 106 112 124" fill="none" stroke="#5a4636" stroke-width="1" opacity="0.5"/>
<path d="M170 84 C178 98 182 118 182 140" fill="none" stroke="#7a6048" stroke-width="1.2" opacity="0.55" filter="url(#b1)"/>
<path d="M116 150 C116 168 120 184 126 198" fill="none" stroke="#3a2c22" stroke-width="1.2" opacity="0.5"/>
<path d="M142 76 C128 82 117 96 111 118 C120 105 131 96 146 90 Z" fill="#0a0706"/>
<path d="M146 77 C160 81 171 94 177 114 C169 101 159 94 146 90 Z" fill="#0c0908"/>
<path d="M138 80 C128 88 120 98 115 110" fill="none" stroke="#4a382c" stroke-width="0.9" opacity="0.6"/>
<path d="M152 80 C162 86 170 96 174 108" fill="none" stroke="#6a523e" stroke-width="0.9" opacity="0.6"/>
<!-- the mask: dark cloth over the nose and jaw, light on the ridge and the right cheek -->
<path d="M106 141 C118 137 131 139 144 129 C155 138 168 136 180 139 C183 156 180 172 171 186 C163 197 155 203 147 206 C133 202 119 192 111 178 C106 167 105 153 106 141 Z" fill="url(#mask)"/>
<path d="M144 131 C145.5 142 147 152 148 163" fill="none" stroke="#8f887f" stroke-width="3" opacity="0.6" filter="url(#b2)"/>
<ellipse cx="168" cy="158" rx="7" ry="16" fill="#77716a" opacity="0.42" filter="url(#b3)"/>
<ellipse cx="120" cy="166" rx="10" ry="22" fill="#050404" opacity="0.6" filter="url(#b6)"/>
<ellipse cx="147" cy="160" rx="6" ry="5" fill="#8a837a" opacity="0.32" filter="url(#b2)"/>
<path d="M152 148 C160 154 170 156 179 153" fill="none" stroke="#6d6760" stroke-width="1.8" opacity="0.4" filter="url(#b1)"/>
<path d="M153 152 C161 159 170 161 178 159" fill="none" stroke="#050404" stroke-width="2" opacity="0.45" filter="url(#b1)"/>
<path d="M139 150 C130 157 119 159 108 155" fill="none" stroke="#050404" stroke-width="2.4" opacity="0.5" filter="url(#b1)"/>
<path d="M147.6 166 C148.4 176 148.2 190 147 205" fill="none" stroke="#040303" stroke-width="1.4" opacity="0.7"/>
<path d="M149.4 166 C150.2 176 150 188 149 200" fill="none" stroke="#6a645d" stroke-width="1" opacity="0.5"/>
<ellipse cx="152" cy="188" rx="11" ry="6" fill="#5f5952" opacity="0.30" filter="url(#b3)"/>
<path d="M111 178 C121 192 134 201 147 206" fill="none" stroke="#040303" stroke-width="5" opacity="0.5" filter="url(#b3)"/>
<path d="M178 174 C172 188 160 199 148 205" fill="none" stroke="#6a645d" stroke-width="1.6" opacity="0.4" filter="url(#b1)"/>
<path d="M106 141 C118 137 131 139 144 129 C155 138 168 136 180 139" fill="none" stroke="#7d766d" stroke-width="1.3" opacity="0.75"/>
<path d="M106 143.4 C118 139.4 131 141.4 144 131.6 C155 140.4 168 138.4 180 141.4" fill="none" stroke="#050404" stroke-width="1.2" opacity="0.7"/>
<!-- the hood's shadow falling across the top of the face -->
<path d="M100 96 C116 74 142 64 166 72 C180 78 190 92 194 110 C180 94 162 86 144 88 C126 90 112 100 104 116 Z" fill="#040303" opacity="0.62" filter="url(#b3)"/>
</g>
<!-- paint: mottling, grain, a vignette -->
<rect width="256" height="256" filter="url(#mottle)" opacity="0.3"/>
<rect width="256" height="256" filter="url(#grain)" opacity="0.35"/>
<rect width="256" height="256" fill="url(#vig)"/>
"""
    return svg(256, body, defs)


def portrait_hood_ink():
    """The same face as the watch's printer cut it for a wanted poster: the painting turned
    to iron-gall ink on bare paper, dark where it was dark, the paper showing through the
    light, with a printer's stipple, a cross-hatched ground behind and the edges worn."""
    painted = portrait_hood()
    head, rest = painted.split("<defs>\n", 1)
    defs, body = rest.split("\n</defs>\n", 1)
    body = body.rsplit("</svg>", 1)[0]
    # No painted ground, glow or canvas: the paper and the cutter's hatching stand behind.
    for part in (
        '<rect width="256" height="256" fill="url(#bg)"/>',
        '<ellipse cx="200" cy="70" rx="70" ry="70" fill="#c89a58" opacity="0.34" filter="url(#b12)"/>',
        '<rect width="256" height="256" filter="url(#mottle)" opacity="0.3"/>',
        '<rect width="256" height="256" filter="url(#grain)" opacity="0.35"/>',
        '<rect width="256" height="256" fill="url(#vig)"/>',
    ):
        assert part in body, part
        body = body.replace(part, "")
    ink = (
        # Ink by darkness: the painting's lightness picks how much ink covers (deep shadow
        # solid, the lit hood and skin bare paper), in the ink's colour, only where it painted.
        '<filter id="ink" x="0" y="0" width="100%" height="100%" color-interpolation-filters="sRGB">'
        '<feColorMatrix type="matrix" values="0.3 0.59 0.11 0 0  0.3 0.59 0.11 0 0  '
        '0.3 0.59 0.11 0 0  0 0 0 0 1"/>'
        '<feComponentTransfer><feFuncR type="table" tableValues="0.96 0.8 0.48 0.2 0.07 0.02 0 0 0 0"/>'
        "</feComponentTransfer>"
        '<feColorMatrix type="matrix" values="0 0 0 0 0.17  0 0 0 0 0.11  0 0 0 0 0.065  '
        '1 0 0 0 0"/>'
        '<feComposite in2="SourceGraphic" operator="in"/>'
        "</filter>",
        # The press: the ink breaks up a little, more in the light parts.
        '<filter id="stipple" x="0" y="0" width="100%" height="100%">'
        '<feTurbulence type="fractalNoise" baseFrequency="1.3" numOctaves="1" seed="3"/>'
        '<feColorMatrix values="0 0 0 0 0.93  0 0 0 0 0.89  0 0 0 0 0.78  0 0 0 -2.6 1.45"/>'
        "</filter>",
        '<pattern id="hatch" width="5" height="5" patternUnits="userSpaceOnUse" '
        'patternTransform="rotate(35)"><path d="M0 0 V5" stroke="#2b1d11" stroke-width="1.1"/></pattern>',
        '<pattern id="hatch2" width="5" height="5" patternUnits="userSpaceOnUse" '
        'patternTransform="rotate(-35)"><path d="M0 0 V5" stroke="#2b1d11" stroke-width="0.8"/></pattern>',
        '<radialGradient id="worn" cx="0.5" cy="0.46" r="0.62">'
        '<stop offset="0.6" stop-color="#fff"/><stop offset="1" stop-color="#fff" stop-opacity="0"/>'
        "</radialGradient>",
        '<mask id="edge"><rect width="256" height="256" fill="url(#worn)"/></mask>',
    )
    out = f"""
<g mask="url(#edge)">
<rect width="256" height="256" fill="url(#hatch)" opacity="0.55"/>
<rect width="256" height="256" fill="url(#hatch2)" opacity="0.22"/>
<g filter="url(#ink)">{body}</g>
<rect width="256" height="256" filter="url(#stipple)" opacity="0.38"/>
</g>
"""
    return svg(256, out, defs + "\n" + "\n".join(ink))


# --------------------------------------------------------------------------------- metal


def gold(view, name="gold"):
    """The one metal: gold lit from the upper left, a dark band, a second light."""
    return (
        f'<linearGradient id="{name}" gradientUnits="userSpaceOnUse" x1="0" y1="0" x2="{view}" y2="{view}">'
        '<stop offset="0" stop-color="#fff4d2"/><stop offset="0.2" stop-color="#edd294"/>'
        '<stop offset="0.46" stop-color="#b48f55"/><stop offset="0.66" stop-color="#f4dfab"/>'
        '<stop offset="0.84" stop-color="#c9a566"/><stop offset="1" stop-color="#8e6c38"/>'
        "</linearGradient>"
    )


def gold_flat(view, name="g"):
    """Gold for solid glyphs: light at the top, deeper at the foot."""
    return (
        f'<linearGradient id="{name}" gradientUnits="userSpaceOnUse" x1="0" y1="0" x2="0" y2="{view}">'
        '<stop offset="0" stop-color="#fff0c8"/><stop offset="0.45" stop-color="#ecd29a"/>'
        '<stop offset="1" stop-color="#c29d5e"/></linearGradient>'
    )


DARK = "#0b0a08"


def dia(cx, cy, r):
    return f"M{cx} {cy - r} L{cx + r} {cy} L{cx} {cy + r} L{cx - r} {cy} Z"


def star4(cx, cy, r, waist=0.2, tall=1.0):
    """A four-pointed sparkle; `tall` stretches the upright points."""
    w = r * waist
    v = r * tall
    pts = [
        (cx, cy - v), (cx + w, cy - w), (cx + r, cy), (cx + w, cy + w),
        (cx, cy + v), (cx - w, cy + w), (cx - r, cy), (cx - w, cy - w),
    ]
    return "M" + " L".join(f"{x:.2f} {y:.2f}" for x, y in pts) + " Z"


def portrait_frame():
    """The portrait's frame (256): a dark diamond ground with the picture's hole, the gold
    edge, a second finer diamond outside it, sparkles in the side points, a small ornament
    in the foot, a little diamond with a star at the upper left."""
    c = 128
    defs = "\n".join([gold(256), blur("s4", 4), blur("s2", 2), blur("s1", 0.9), blur("s8", 8)])
    hole, edge, back, outer = 90, 94, 111, 105
    seg = []
    # The outer diamond as four runs that leave the points open.
    corners = [(c, c - outer), (c + outer, c), (c, c + outer), (c - outer, c)]
    for i in range(4):
        (x0, y0), (x1, y1) = corners[i], corners[(i + 1) % 4]
        a, b = 0.17, 0.83
        seg.append(
            f"M{x0 + (x1 - x0) * a:.1f} {y0 + (y1 - y0) * a:.1f} "
            f"L{x0 + (x1 - x0) * b:.1f} {y0 + (y1 - y0) * b:.1f}"
        )
    oc = 66  # the little diamond at the upper left
    body = f"""
<path d="{dia(c, c + 2, back - 4)}" fill="none" stroke="#000" stroke-width="20" opacity="0.8" filter="url(#s8)"/>
<path d="{dia(c, c, back)} {dia(c, c, hole)}" fill="{DARK}" fill-rule="evenodd"/>
<path d="{dia(c, c, hole)}" fill="none" stroke="#000" stroke-width="9" opacity="0.75" filter="url(#s4)"/>
<path d="{dia(c, c, back)}" fill="none" stroke="#3a2e1c" stroke-width="0.8" opacity="0.9"/>
<!-- the gold edge: a dark bed, the metal, a fine light on its inner lip -->
<path d="{dia(c, c, edge)}" fill="none" stroke="#120d05" stroke-width="5.2"/>
<path d="{dia(c, c, edge)}" fill="none" stroke="url(#gold)" stroke-width="3" stroke-linejoin="miter"/>
<path d="{dia(c, c, edge - 0.6)}" fill="none" stroke="#fff6dc" stroke-width="0.6" opacity="0.55"/>
<path d="{dia(c, c, hole - 3.4)}" fill="none" stroke="#b79763" stroke-width="0.7" opacity="0.55"/>
<!-- the outer diamond, open at the points; a deeper V under the foot -->
<path d="{' '.join(seg)}" fill="none" stroke="#120d05" stroke-width="3"/>
<path d="{' '.join(seg)}" fill="none" stroke="url(#gold)" stroke-width="1.5" stroke-linecap="round"/>
<path d="M{c - 30} {c + 97} L{c} {c + 127} L{c + 30} {c + 97}" fill="none" stroke="#120d05" stroke-width="3.4"/>
<path d="M{c - 30} {c + 97} L{c} {c + 127} L{c + 30} {c + 97}" fill="none" stroke="url(#gold)" stroke-width="1.8" stroke-linejoin="miter"/>
<path d="{star4(c, c + 113, 5.2, 0.24, 1.5)}" fill="url(#gold)"/>
<!-- the top point: a small diamond and two lines running off it -->
<path d="M{c - 15} {c - 96} L{c} {c - 111} L{c + 15} {c - 96}" fill="none" stroke="url(#gold)" stroke-width="1.4"/>
<path d="{dia(c, c - 119, 4.2)}" fill="url(#gold)" stroke="#120d05" stroke-width="0.8"/>
<!-- sparkles inside the side points, an ornament inside the foot -->
<path d="{star4(c - 76, c, 8.5, 0.2)}" fill="#000" opacity="0.6" filter="url(#s2)"/>
<path d="{star4(c + 76, c, 8.5, 0.2)}" fill="#000" opacity="0.6" filter="url(#s2)"/>
<path d="{star4(c - 76, c, 7.5, 0.2)}" fill="url(#gold)"/>
<path d="{star4(c + 76, c, 7.5, 0.2)}" fill="url(#gold)"/>
<path d="{star4(c, c + 72, 7.5, 0.2, 1.7)}" fill="#000" opacity="0.6" filter="url(#s2)"/>
<path d="{star4(c, c + 72, 6.5, 0.2, 1.7)}" fill="url(#gold)"/>
<path d="M{c - 13} {c + 70} Q{c - 6} {c + 71} {c - 3} {c + 78} M{c + 13} {c + 70} Q{c + 6} {c + 71} {c + 3} {c + 78}" fill="none" stroke="url(#gold)" stroke-width="1.1" stroke-linecap="round"/>
<!-- the little diamond at the upper left: a ring and a star -->
<path d="{dia(oc, oc + 2, 31)}" fill="#000" opacity="0.7" filter="url(#s4)"/>
<path d="{dia(oc, oc, 27)}" fill="{DARK}" stroke="#120d05" stroke-width="3.6"/>
<path d="{dia(oc, oc, 27)}" fill="none" stroke="url(#gold)" stroke-width="1.7"/>
<path d="{dia(oc, oc, 22.4)}" fill="none" stroke="#8a6d3c" stroke-width="0.7" opacity="0.8"/>
<circle cx="{oc}" cy="{oc}" r="8.2" fill="none" stroke="url(#gold)" stroke-width="1.3"/>
<path d="{star4(oc, oc, 14.5, 0.13)}" fill="url(#gold)"/>
<path d="M{oc - 5} {oc - 5} l-3.4 -3.4 M{oc + 5} {oc - 5} l3.4 -3.4 M{oc - 5} {oc + 5} l-3.4 3.4 M{oc + 5} {oc + 5} l3.4 3.4" stroke="url(#gold)" stroke-width="1.1" stroke-linecap="round"/>
<path d="M{oc + 13} {oc + 21} l8 8 M{oc + 21} {oc + 13} l8 8" stroke="url(#gold)" stroke-width="1.2" opacity="0.9"/>
"""
    return svg(256, body, defs)


def map_ring():
    """The round map's ring (256): the metal band, a fine inner line, the lens's shade on
    the map, diamonds at east, south and west, small ones between, the N badge at the top."""
    c = 128
    import math

    defs = "\n".join([gold(256), blur("s4", 4), blur("s6", 7), blur("s1", 1)])
    marks = []
    for k in range(1, 8):
        a = math.radians(k * 45)
        x, y = c + 117 * math.sin(a), c - 117 * math.cos(a)
        if k % 2 == 0:
            marks.append(f'<path d="{dia(round(x, 2), round(y, 2), 6.6)}" fill="#120d05"/>')
            marks.append(f'<path d="{dia(round(x, 2), round(y, 2), 5)}" fill="url(#gold)"/>')
            marks.append(f'<path d="{dia(round(x, 2), round(y, 2), 1.8)}" fill="#2a1f10"/>')
            ox, oy = c + 126 * math.sin(a), c - 126 * math.cos(a)
            marks.append(f'<path d="{star4(round(ox, 2), round(oy, 2), 2.6, 0.3)}" fill="url(#gold)"/>')
        else:
            marks.append(f'<path d="{dia(round(x, 2), round(y, 2), 3.6)}" fill="#120d05"/>')
            marks.append(f'<path d="{dia(round(x, 2), round(y, 2), 2.5)}" fill="url(#gold)"/>')
    body = f"""
<circle cx="{c}" cy="{c + 2}" r="119" fill="none" stroke="#000" stroke-width="9" opacity="0.7" filter="url(#s4)"/>
<circle cx="{c}" cy="{c}" r="107" fill="none" stroke="#000" stroke-width="16" opacity="0.62" filter="url(#s6)"/>
<circle cx="{c}" cy="{c}" r="117" fill="none" stroke="#120d05" stroke-width="6.4"/>
<circle cx="{c}" cy="{c}" r="117" fill="none" stroke="url(#gold)" stroke-width="3.6"/>
<circle cx="{c}" cy="{c}" r="117.9" fill="none" stroke="#fff6dc" stroke-width="0.6" opacity="0.5"/>
<circle cx="{c}" cy="{c}" r="111.6" fill="none" stroke="#a88a56" stroke-width="0.8" opacity="0.8"/>
{chr(10).join(marks)}
<!-- N: a dark shield hung on the ring, its letter in ivory -->
<path d="M111 2 H145 V25 L128 39 L111 25 Z" fill="#000" opacity="0.6" filter="url(#s1)"/>
<path d="M112.5 1.5 H143.5 V24 L128 36.6 L112.5 24 Z" fill="{DARK}" stroke="url(#gold)" stroke-width="1.1"/>
<path d="M120.2 7.6 H123.6 L132.6 18.4 V7.6 H135.8 V24 H132.6 L123.4 13 V24 H120.2 Z" fill="#f6eedc"/>
"""
    return svg(256, body, defs)


def marker(pointer):
    """The followed quest's diamond (64): dark, a double gold edge, a star; `pointer` adds
    the small triangle above it for the compass."""
    cy = 36 if pointer else 32
    r = 24 if pointer else 27
    defs = "\n".join([gold(64), blur("s2", 1.6), blur("s3", 3)])
    tri = '<path d="M32 2.5 L35.8 8.6 H28.2 Z" fill="url(#gold)"/>' if pointer else ""
    body = f"""
<path d="{dia(32, cy + 1, r + 2)}" fill="#000" opacity="0.75" filter="url(#s3)"/>
<path d="{dia(32, cy, r)}" fill="{DARK}" stroke="#120d05" stroke-width="4"/>
<path d="{dia(32, cy, r)}" fill="none" stroke="url(#gold)" stroke-width="2.4"/>
<path d="{dia(32, cy, r - 5)}" fill="none" stroke="url(#gold)" stroke-width="0.9" opacity="0.8"/>
<path d="{star4(32, cy, r * 0.56, 0.3)}" fill="#f6e2ae" opacity="0.5" filter="url(#s2)"/>
<path d="{star4(32, cy, r * 0.56, 0.3)}" fill="url(#gold)"/>
{tri}
"""
    return svg(64, body, defs)


def bullet(kind):
    defs = gold(32)
    if kind == "ring":
        body = '<circle cx="16" cy="16" r="10" fill="none" stroke="#120d05" stroke-width="4.4"/><circle cx="16" cy="16" r="10" fill="none" stroke="url(#gold)" stroke-width="2.4"/>'
    else:
        body = (
            f'<path d="{dia(16, 16, 12.5)}" fill="{DARK}" stroke="#120d05" stroke-width="4"/>'
            f'<path d="{dia(16, 16, 12.5)}" fill="none" stroke="url(#gold)" stroke-width="2.2"/>'
            f'<path d="{dia(16, 16, 4.6)}" fill="url(#gold)"/>'
        )
    return svg(32, body, defs)


def tick():
    """A cardinal's diamond on the compass line (32)."""
    body = (
        f'<path d="{dia(16, 16, 11)}" fill="#120d05"/>'
        f'<path d="{dia(16, 16, 8.6)}" fill="url(#gold)"/>'
        f'<path d="{dia(16, 16, 3)}" fill="#3a2a12" opacity="0.7"/>'
    )
    return svg(32, body, gold(32))


# -------------------------------------------------------------------------------- glyphs

# The menu's glyphs (64): solid shapes; `K` marks what takes the dark cut-outs.
GLYPHS = {
    # A hooded head and shoulders, the face masked.
    "character": '<path d="M32 5 C19 5 12.5 15.5 12.5 28 C12.5 35.5 15.5 41.5 20.5 45 L43.5 45 C48.5 41.5 51.5 35.5 51.5 28 C51.5 15.5 45 5 32 5 Z M32 14 C24 14 20 20.4 20 28.6 C20 35.4 24.4 40.2 32 41.6 C39.6 40.2 44 35.4 44 28.6 C44 20.4 39.6 14 32 14 Z" fill="G" fill-rule="evenodd"/><path d="M22.4 31 C26 29.4 29.6 30.4 32 28.2 C34.4 30.4 38 29.4 41.6 31 C41 35.6 37.4 38.6 32 39.6 C26.6 38.6 23 35.6 22.4 31 Z" fill="G"/><path d="M24 24.6 L30.4 26.4 L29.6 28 L24.6 27 Z M40 24.6 L33.6 26.4 L34.4 28 L39.4 27 Z" fill="G"/><path d="M5 60 C7 51 14.5 47.4 22.5 46.4 L32 52.5 L41.5 46.4 C49.5 47.4 57 51 59 60 Z" fill="G"/>',
    # A sack tied at the neck, the cord's two ends standing.
    "bag": '<path d="M24.5 17.5 C27.5 19.2 36.5 19.2 39.5 17.5 C40.5 20 41 21.6 42.5 23 C50.5 28 56 36.5 56 45.5 C56 55 47.5 59 32 59 C16.5 59 8 55 8 45.5 C8 36.5 13.5 28 21.5 23 C23 21.6 23.5 20 24.5 17.5 Z" fill="G"/><path d="M22.6 9.2 C25.5 7.6 28.6 9.6 30.2 13 C31.2 13.6 32.8 13.6 33.8 13 C35.4 9.6 38.5 7.6 41.4 9.2 C39.6 11 39.2 13.4 39.6 15.4 C36.6 17 27.4 17 24.4 15.4 C24.8 13.4 24.4 11 22.6 9.2 Z" fill="G"/><path d="M16.5 38 C22 33.5 42 33.5 47.5 38" fill="none" stroke="K" stroke-width="2" stroke-linecap="round"/><path d="M26 6 Q29 3.4 31 6.6 M38 6 Q35 3.4 33 6.6" fill="none" stroke="G" stroke-width="1.8" stroke-linecap="round"/>',
    # A compass rose: four long points, a ring, four short points.
    "skills": '<path d="M32 2 L35.4 28.6 L62 32 L35.4 35.4 L32 62 L28.6 35.4 L2 32 L28.6 28.6 Z" fill="G"/><path d="M32 16 A16 16 0 1 1 31.99 16 Z M32 19.4 A12.6 12.6 0 1 0 32.01 19.4 Z" fill="G" fill-rule="evenodd"/><path d="M18.4 18.4 L27 27 M45.6 18.4 L37 27 M18.4 45.6 L27 37 M45.6 45.6 L37 37" stroke="G" stroke-width="2.2" stroke-linecap="round"/><circle cx="32" cy="32" r="3" fill="K"/>',
    # Spells: a wand rising to a four-pointed star, two sparks beside it.
    "spells": '<path d="M10.6 60 L4 53.4 L33.4 24 L40 30.6 Z" fill="G"/><path d="M13.6 45.2 L18.8 50.4" stroke="K" stroke-width="2.4"/><path d="' + star4(45, 19, 15, 0.22) + '" fill="G"/><path d="' + star4(21, 15, 6.5, 0.24) + '" fill="G"/><path d="' + star4(52, 45, 5.5, 0.24) + '" fill="G"/>',
    # A draught on you: a round flask with a long neck, a stopper, a shine.
    "fx_draught": '<path d="M26 6 H38 V11 H36 V22.4 C46.4 25.4 53 34 53 43.6 C53 54.6 43.6 61 32 61 C20.4 61 11 54.6 11 43.6 C11 34 17.6 25.4 28 22.4 V11 H26 Z" fill="G"/><path d="M15.6 42 C17.6 36.6 22 33 27 31.6" fill="none" stroke="K" stroke-width="2.6" stroke-linecap="round"/><path d="M14.4 46.4 H49.6" stroke="K" stroke-width="2"/>',
    # Something harmful in the blood: a drop with a cut across it.
    "fx_venom": '<path d="M32 4 C40 17 51 28 51 40.6 C51 52 42.4 60 32 60 C21.6 60 13 52 13 40.6 C13 28 24 17 32 4 Z" fill="G"/><path d="M21 36 L43 50 M43 36 L21 50" stroke="K" stroke-width="3.4" stroke-linecap="round"/>',
    # A coated blade: a short sword point down, a drop at its tip.
    "fx_coat": '<path d="M27 4 H37 V8 H44 V13 H37 V40 L32 49 L27 40 V13 H20 V8 H27 Z" fill="G"/><path d="M30.4 15 V39" stroke="K" stroke-width="1.8"/><path d="M32 51.6 C35 56 37.4 58.4 37.4 60.6 C37.4 62.6 35 64 32 64 C29 64 26.6 62.6 26.6 60.6 C26.6 58.4 29 56 32 51.6 Z" fill="G"/>',
    # A diamond with an exclamation mark.
    "quest_mark": '<path d="M32 3 L61 32 L32 61 L3 32 Z M32 9.4 L9.4 32 L32 54.6 L54.6 32 Z" fill="G" fill-rule="evenodd"/><path d="M28.8 18.5 H35.2 L33.9 36.5 H30.1 Z" fill="G"/><circle cx="32" cy="43.2" r="3.4" fill="G"/>',
    # A map in three folds, a route marked on it.
    "map": '<path d="M5 14 L22 8.5 V50 L5 55.5 Z M24.6 8.6 L39.4 14 V55.4 L24.6 50 Z M42 14 L59 8.5 V50 L42 55.5 Z" fill="G"/><path d="M10 24 C13 22 15 29 18 27 M29.5 24 L34 29 M34 24 L29.5 29 M47 40 C50 37 52 43 55 39" stroke="K" stroke-width="1.8" fill="none" stroke-linecap="round"/><circle cx="32" cy="40" r="2.6" fill="K"/>',
    # An open book.
    "codex": '<path d="M5 13 C13 10 23.5 10.4 30.4 15.4 V55 C23.5 50.6 13 50 5 52 Z M59 13 C51 10 40.5 10.4 33.6 15.4 V55 C40.5 50.6 51 50 59 52 Z" fill="G"/><path d="M3 55.6 C12 53 24 53.6 32 58.6 C40 53.6 52 53 61 55.6" fill="none" stroke="G" stroke-width="2.2" stroke-linecap="round"/><path d="M10 21 C15.5 19.8 21 20 25.6 22.2 M10 28.6 C15.5 27.4 21 27.6 25.6 29.8 M10 36.2 C15.5 35 21 35.2 25.6 37.4 M38.4 22.2 C43 20 48.5 19.8 54 21 M38.4 29.8 C43 27.6 48.5 27.4 54 28.6 M38.4 37.4 C43 35.2 48.5 35 54 36.2" fill="none" stroke="K" stroke-width="1.5" stroke-linecap="round"/>',
    # A quill over a line of writing.
    "save": '<path d="M57 4 C40 7.5 25.5 20 17.5 38.5 L13.5 50 L17.6 52 L24 42.4 C38.4 36.4 51 22.4 57 4 Z" fill="G"/><path d="M13.6 50.4 L7.6 60" stroke="G" stroke-width="3" stroke-linecap="round"/><path d="M22 40 C30 30 40 20 50.4 11.6" stroke="K" stroke-width="1.7" fill="none" stroke-linecap="round"/><path d="M28 58.4 H58" stroke="G" stroke-width="2.8" stroke-linecap="round"/>',
    # A cog.
    "settings": '<path fill="G" fill-rule="evenodd" d="M27.21 14.13 L28.25 8.3 L35.75 8.3 L36.79 14.13 A18.5 18.5 0 0 1 41.25 15.98 L46.11 12.58 L51.42 17.89 L48.02 22.75 A18.5 18.5 0 0 1 49.87 27.21 L55.7 28.25 L55.7 35.75 L49.87 36.79 A18.5 18.5 0 0 1 48.02 41.25 L51.42 46.11 L46.11 51.42 L41.25 48.02 A18.5 18.5 0 0 1 36.79 49.87 L35.75 55.7 L28.25 55.7 L27.21 49.87 A18.5 18.5 0 0 1 22.75 48.02 L17.89 51.42 L12.58 46.11 L15.98 41.25 A18.5 18.5 0 0 1 14.13 36.79 L8.3 35.75 L8.3 28.25 L14.13 27.21 A18.5 18.5 0 0 1 15.98 22.75 L12.58 17.89 L17.89 12.58 L22.75 15.98 A18.5 18.5 0 0 1 27.21 14.13 Z M23 32 A9 9 0 1 0 41 32 A9 9 0 1 0 23 32 Z"/>',
    # A door and the way out of it.
    "exit": '<path d="M30 9.6 H11.6 V54.4 H30" fill="none" stroke="G" stroke-width="4" stroke-linejoin="miter" stroke-linecap="square"/><path d="M24 28.6 H42 V20.4 L56 32 L42 43.6 V35.4 H24 Z" fill="G"/>',
    # Continue: a road's chevrons running on into a diamond.
    "continue": '<path d="M32 4 L60 32 L32 60 L4 32 Z M32 10.6 L10.6 32 L32 53.4 L53.4 32 Z" fill="G" fill-rule="evenodd"/><path d="M22.6 21 L34 32 L22.6 43 H30.4 L41.8 32 L30.4 21 Z" fill="G"/><path d="M33.6 24.4 L41.2 32 L33.6 39.6" fill="none" stroke="G" stroke-width="2.4" stroke-linejoin="miter" opacity="0.7"/>',
    # New Game: the sun coming up over the hills.
    "new": '<path d="M12.8 40 A19.2 19.2 0 0 1 51.2 40 Z" fill="G"/><path d="M32 6 L34.4 16.4 H29.6 Z M9.4 15.4 L18.8 21.4 L15.4 24.8 Z M54.6 15.4 L48.6 24.8 L45.2 21.4 Z M2.6 34.4 L12.6 32 V36.6 Z M61.4 34.4 L51.4 36.6 V32 Z" fill="G"/><path d="M3 45.4 C12 41 19.4 41 26 44 C32.6 47 40 46.8 47 43.6 C52 41.4 57 41.4 61 43 V49 H3 Z" fill="G"/><path d="M8 55 H56" stroke="G" stroke-width="2.6" stroke-linecap="round"/><path d="M20.8 34 C24.6 28 39.4 28 43.2 34" fill="none" stroke="K" stroke-width="1.6" stroke-linecap="round"/>',
    # Load Game: an hourglass, the sand half run.
    "load": '<path d="M14 5 H50 V10.4 H14 Z M14 53.6 H50 V59 H14 Z" fill="G"/><path d="M18.4 10.4 H45.6 C45.6 21 39 26.6 34.6 32 C39 37.4 45.6 43 45.6 53.6 H18.4 C18.4 43 25 37.4 29.4 32 C25 26.6 18.4 21 18.4 10.4 Z M22.6 14 C23.6 21 28 25.2 32 29.6 C36 25.2 40.4 21 41.4 14 Z M22.6 50 H41.4 C40.4 44.4 36.4 40 32 35.6 C27.6 40 23.6 44.4 22.6 50 Z" fill="G" fill-rule="evenodd"/><path d="M26 18.4 H38 C37 21.6 34.6 24 32 26.4 C29.4 24 27 21.6 26 18.4 Z M24.6 49.6 C26 45 29 42.6 32 41.4 C35 42.6 38 45 39.4 49.6 Z" fill="G"/><path d="M32 28 V41" stroke="G" stroke-width="1.2"/>',
    # The sun and the moon by the clock.
    "sun": '<circle cx="32" cy="32" r="11.5" fill="G"/><path d="M32 4 L34.4 14.5 H29.6 Z M32 60 L34.4 49.5 H29.6 Z M4 32 L14.5 29.6 V34.4 Z M60 32 L49.5 29.6 V34.4 Z M12.2 12.2 L21.3 18 L18 21.3 Z M51.8 12.2 L46 21.3 L42.7 18 Z M12.2 51.8 L18 42.7 L21.3 46 Z M51.8 51.8 L42.7 46 L46 42.7 Z" fill="G"/>',
    "moon": '<path d="M40 7 C23.5 9 13 21.5 13 36 C13 50 25.5 58.5 38 58.5 C46.5 58.5 53 54.5 57 48 C40.5 50.5 28 40 28 26 C28 18 32 11.5 40 7 Z" fill="G"/><path d="M46 14 l1.4 3.6 3.6 1.4 -3.6 1.4 -1.4 3.6 -1.4 -3.6 -3.6 -1.4 3.6 -1.4 Z" fill="G"/>',
}

def horseshoe(cx, cy, k):
    """A horseshoe opening upward, `k` times its 64-unit size, about (cx, cy): the iron as a
    thick gold stroke with square heels, six dark nail holes along it."""
    def p(x, y):
        return f"{cx + (x - 32) * k:.2f} {cy + (y - 32) * k:.2f}"
    w = 7.2 * k
    shoe = (
        f'<path d="M {p(22.5, 13)} C {p(13.5, 25)} {p(14.5, 43.5)} {p(32, 50)} '
        f'C {p(49.5, 43.5)} {p(50.5, 25)} {p(41.5, 13)}" fill="none" stroke="E" '
        f'stroke-width="{w + 3.2 * k:.2f}" stroke-linecap="square"/>'
        f'<path d="M {p(22.5, 13)} C {p(13.5, 25)} {p(14.5, 43.5)} {p(32, 50)} '
        f'C {p(49.5, 43.5)} {p(50.5, 25)} {p(41.5, 13)}" fill="none" stroke="G" '
        f'stroke-width="{w:.2f}" stroke-linecap="square"/>'
    )
    holes = "".join(
        f'<circle cx="{cx + (x - 32) * k * s:.2f}" cy="{cy + (y - 32) * k:.2f}" r="{1.25 * k:.2f}" fill="E"/>'
        for (x, y) in [(18.6, 24.5), (17.6, 33.5), (21.4, 41.6)]
        for s in (1, -1)
    )
    return shoe + holes


# The statuses (64): fine gold line work, a frame and a sign.
ROUND = '<circle cx="32" cy="32" r="25" fill="D" stroke="E" stroke-width="4.4"/><circle cx="32" cy="32" r="25" fill="none" stroke="G" stroke-width="1.7"/><path d="M32 3 L34.6 7.6 L32 10.4 L29.4 7.6 Z M32 61 L34.6 56.4 L32 53.6 L29.4 56.4 Z M3 32 L7.6 29.4 L10.4 32 L7.6 34.6 Z M61 32 L56.4 29.4 L53.6 32 L56.4 34.6 Z" fill="G"/>'
STATUS = {
    # Following a quest: a diamond and a star.
    "quest": '<path d="M32 4 L60 32 L32 60 L4 32 Z" fill="D" stroke="E" stroke-width="4.4"/><path d="M32 4 L60 32 L32 60 L4 32 Z" fill="none" stroke="G" stroke-width="1.8"/><path d="' + star4(32, 32, 14, 0.24) + '" fill="G"/><circle cx="32" cy="32" r="2.2" fill="E"/>',
    # Hurt: a drop falling from a cut heart.
    "hurt": ROUND + '<path d="M32 46 C24 40 18.6 35 18.6 28.6 C18.6 24 22 21 25.6 21 C28.2 21 30.6 22.4 32 24.8 C33.4 22.4 35.8 21 38.4 21 C42 21 45.4 24 45.4 28.6 C45.4 35 40 40 32 46 Z" fill="none" stroke="G" stroke-width="2.2" stroke-linejoin="round"/><path d="M33.4 25.6 L29.4 31.6 L34 34 L31 40" fill="none" stroke="G" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>',
    # Heavily laden: a weight on its ring.
    "load": ROUND + '<path d="M24 28 H40 L44.4 45 H19.6 Z" fill="none" stroke="G" stroke-width="2.2" stroke-linejoin="round"/><circle cx="32" cy="22.6" r="4.2" fill="none" stroke="G" stroke-width="2"/><path d="M27 36.6 H37" stroke="G" stroke-width="2" stroke-linecap="round"/>',
    # Riding: a horseshoe, its nail holes dark, in the round frame.
    "mount": ROUND + horseshoe(32, 32, 0.74),
    # Your horse on the maps: a horseshoe in the quest's diamond.
    "horse": '<path d="M32 4 L60 32 L32 60 L4 32 Z" fill="D" stroke="E" stroke-width="4.4"/><path d="M32 4 L60 32 L32 60 L4 32 Z" fill="none" stroke="G" stroke-width="1.8"/>' + horseshoe(32, 33.5, 0.74),
    # Nearly the next level: a rising star between laurels.
    "level": '<path d="' + star4(32, 29, 17, 0.2, 1.25) + '" fill="G" stroke="E" stroke-width="1"/><path d="M12 34 C12 46 20 54 30 56 M52 34 C52 46 44 54 34 56" fill="none" stroke="G" stroke-width="1.8" stroke-linecap="round"/><path d="M12.4 40 l-5 -2.6 M14.6 46 l-5.4 -0.6 M18.6 51 l-5 1.6 M51.6 40 l5 -2.6 M49.4 46 l5.4 -0.6 M45.4 51 l5 1.6" stroke="G" stroke-width="1.8" stroke-linecap="round"/>',
}


def snowflake():
    """Six arms, each with two pairs of short branches."""
    import math
    parts = []
    for i in range(6):
        a = math.radians(60 * i)
        dx, dy = math.sin(a), -math.cos(a)
        tip = (32 + 27 * dx, 32 + 27 * dy)
        parts.append(f"M32 32 L{tip[0]:.2f} {tip[1]:.2f}")
        for at, reach in ((13.0, 8.0), (20.5, 6.0)):
            base = (32 + at * dx, 32 + at * dy)
            for side in (-1, 1):
                b = a + side * math.radians(42)
                end = (base[0] + reach * math.sin(b), base[1] - reach * math.cos(b))
                parts.append(f"M{base[0]:.2f} {base[1]:.2f} L{end[0]:.2f} {end[1]:.2f}")
    return (
        f'<path d="{" ".join(parts)}" stroke="G" stroke-width="3.4" stroke-linecap="round" fill="none"/>'
        f'<path d="{dia(32, 32, 6.5)}" fill="G"/><path d="{dia(32, 32, 2.6)}" fill="K"/>'
    )


def small_flake():
    """A small six-armed snowflake for the cold need."""
    import math
    parts = []
    for i in range(6):
        a = math.radians(60 * i)
        dx, dy = math.sin(a), -math.cos(a)
        tip = (32 + 14 * dx, 32 + 14 * dy)
        parts.append(f"M32 32 L{tip[0]:.2f} {tip[1]:.2f}")
        base = (32 + 9 * dx, 32 + 9 * dy)
        for side in (-1, 1):
            b = a + side * math.radians(45)
            end = (base[0] + 4.6 * math.sin(b), base[1] - 4.6 * math.cos(b))
            parts.append(f"M{base[0]:.2f} {base[1]:.2f} L{end[0]:.2f} {end[1]:.2f}")
    return f'<path d="{" ".join(parts)}" fill="none" stroke="G" stroke-width="2" stroke-linecap="round"/>'


# The survival needs (64), in the statuses' manner: a ring and a sign.
NEEDS = {
    # Tired: a crescent moon and a z.
    "tired": ROUND + '<path d="M36.4 18.6 C28.6 19.8 23.4 26.2 23.4 33.4 C23.4 40.8 29.4 46.2 36.4 46.2 C40.2 46.2 43.2 44.8 45.4 42.4 C37 42.6 30.8 36.4 30.8 28.8 C30.8 24.8 33 21.2 36.4 18.6 Z" fill="none" stroke="G" stroke-width="2.2" stroke-linejoin="round"/><path d="M40.6 19.6 H46.4 L40.6 26.4 H46.4" fill="none" stroke="G" stroke-width="1.8" stroke-linejoin="round" stroke-linecap="round"/>',
    "cold": ROUND + small_flake(),
    # Hot: a sun over a shimmer of heat.
    "hot": ROUND + '<circle cx="32" cy="28" r="6.2" fill="none" stroke="G" stroke-width="2.2"/><path d="M32 16.4 V19.4 M32 36.6 V39.6 M20.4 28 H23.4 M40.6 28 H43.6 M23.8 19.8 L26 22 M40.2 19.8 L38 22 M23.8 36.2 L26 34 M40.2 36.2 L38 34" stroke="G" stroke-width="1.9" stroke-linecap="round"/><path d="M22 44.6 Q25 42.2 28 44.6 T34 44.6 T40 44.6 T44 44" fill="none" stroke="G" stroke-width="1.8" stroke-linecap="round"/>',
    # Hungry: an empty bowl and its spoon.
    "hungry": ROUND + '<path d="M19.4 33 H44.6 C44.6 40.6 39 45.6 32 45.6 C25 45.6 19.4 40.6 19.4 33 Z" fill="none" stroke="G" stroke-width="2.2" stroke-linejoin="round"/><path d="M30.6 29.4 L40.6 19.4" stroke="G" stroke-width="2.2" stroke-linecap="round"/><ellipse cx="43" cy="17" rx="2.4" ry="3.8" transform="rotate(45 43 17)" fill="none" stroke="G" stroke-width="1.8"/>',
    # Wet: a drop over ripples.
    "wet": ROUND + '<path d="M32 16.4 C35.8 23 40.4 27.8 40.4 33.6 C40.4 38.6 36.6 42 32 42 C27.4 42 23.6 38.6 23.6 33.6 C23.6 27.8 28.2 23 32 16.4 Z" fill="none" stroke="G" stroke-width="2.2" stroke-linejoin="round"/><path d="M19.6 46.6 Q25.8 44.4 32 46.6 T44.4 46.6" fill="none" stroke="G" stroke-width="1.8" stroke-linecap="round"/><path d="M28.4 34.4 C28.4 31.6 30 29.2 31.4 27.6" fill="none" stroke="G" stroke-width="1.4" stroke-linecap="round"/>',
    # Poisoned: a flask with a bubbling dose in it.
    "poison": ROUND + '<path d="M28.4 16.4 H35.6 M29.8 16.4 V25.2 L21.8 39.8 C20.6 42.4 22.2 45.4 25.2 45.4 H38.8 C41.8 45.4 43.4 42.4 42.2 39.8 L34.2 25.2 V16.4" fill="none" stroke="G" stroke-width="2.1" stroke-linejoin="round" stroke-linecap="round"/><path d="M24.6 35.6 H39.4 L42.2 39.8 C43.4 42.4 41.8 45.4 38.8 45.4 H25.2 C22.2 45.4 20.6 42.4 21.8 39.8 Z" fill="G"/><circle cx="30.4" cy="31" r="1.5" fill="G"/><circle cx="34.6" cy="28.2" r="1.1" fill="G"/>',
}


# The spells (64): solid gold shapes in the menu's manner, one for each kind of magic the
# hero can slot (fire, frost, storm, heal, ward, light, stone, shadow).
SPELLS = {
    # A flame with a hotter heart cut out of it.
    "fire": '<path d="M32 4 C36 14 47 20.5 48.4 34 C49.6 47 41.4 59 32 59 C22.6 59 14.4 47.6 15.6 36 C16.4 28.4 20.6 23 24 17.6 C25 23.6 27.2 27 30.2 28.2 C28.8 19.4 29.8 11.4 32 4 Z" fill="G"/><path d="M32 30.4 C35.4 36.4 40.4 39.6 40.4 46.4 C40.4 51.6 36.6 54.8 32 54.8 C27.4 54.8 23.6 51.6 23.6 46.4 C23.6 41.2 27.8 38 32 30.4 Z" fill="K"/>',
    "frost": snowflake(),
    # A cloud and the bolt out of it.
    "storm": '<path d="M14.6 26.4 C14.6 18.8 20.6 13.8 27.4 14.8 C30.4 8.8 36.4 6.2 42.4 8.6 C47.8 10.6 50.8 15.6 50.4 20.6 C55.2 21.6 58.2 25.6 57.8 30 C57.4 34.6 53.4 37.6 49 37.6 H17.6 C12.6 37.2 9.6 33.6 10 29.6 C10.4 27.8 12.4 26.6 14.6 26.4 Z" fill="G"/><path d="M34 31 L24.4 48.6 H31.4 L27 61.4 L42.4 42.4 H34.6 L39.8 31 Z" fill="G" stroke="E" stroke-width="2"/><path d="M18 31 C24 33 40 33 48 30.6" fill="none" stroke="K" stroke-width="1.6" stroke-linecap="round"/>',
    # A drop with a cross cut out of it.
    "heal": '<path d="M32 4.6 C40.4 17.6 50.4 28 50.4 40.4 C50.4 51.4 42.2 59.4 32 59.4 C21.8 59.4 13.6 51.4 13.6 40.4 C13.6 28 23.6 17.6 32 4.6 Z" fill="G"/><path d="M29 29.4 H35 V36.8 H42.4 V42.8 H35 V50.2 H29 V42.8 H21.6 V36.8 H29 Z" fill="K"/>',
    # A shield with an inner edge and a star on it.
    "ward": '<path d="M32 4 L54.4 11.4 V30 C54.4 44.4 45.4 54.4 32 60.4 C18.6 54.4 9.6 44.4 9.6 30 V11.4 Z" fill="G"/><path d="M32 10.6 L48.4 16 V30 C48.4 40.6 42 48.8 32 53.8 C22 48.8 15.6 40.6 15.6 30 V16 Z" fill="none" stroke="K" stroke-width="2"/><path d="' + star4(32, 31, 12.5, 0.22, 1.2) + '" fill="K"/>',
    # A radiant star over a smaller one turned between its points.
    "light": '<path d="' + star4(32, 32, 29, 0.15) + '" fill="G"/><path d="' + star4(32, 32, 19, 0.26) + '" fill="G" transform="rotate(45 32 32)"/><circle cx="32" cy="32" r="8.4" fill="none" stroke="K" stroke-width="1.8"/><circle cx="32" cy="32" r="3.2" fill="K"/>',
    # A cut stone, its facets marked, on the ground.
    "stone": '<path d="M12.4 46 L8 31 L18.4 15.6 L36.4 9 L52.4 17.4 L57.6 33.6 L50.4 48.4 L30 54.4 Z" fill="G"/><path d="M18.4 15.6 L26.4 30.4 L36.4 9 M26.4 30.4 L8 31 M26.4 30.4 L40.4 34.4 L52.4 17.4 M40.4 34.4 L57.6 33.6 M40.4 34.4 L30 54.4 M26.4 30.4 L12.4 46" fill="none" stroke="K" stroke-width="1.7" stroke-linejoin="round"/><path d="M5 59.6 H59" stroke="G" stroke-width="2.6" stroke-linecap="round"/>',
    # An open eye with a slit pupil.
    "shadow": '<path d="M3.6 32 C13.6 18 23.6 12.6 32 12.6 C40.4 12.6 50.4 18 60.4 32 C50.4 46 40.4 51.4 32 51.4 C23.6 51.4 13.6 46 3.6 32 Z M11.4 32 C18.6 41.4 25.4 45.4 32 45.4 C38.6 45.4 45.4 41.4 52.6 32 C45.4 22.6 38.6 18.6 32 18.6 C25.4 18.6 18.6 22.6 11.4 32 Z" fill="G" fill-rule="evenodd"/><circle cx="32" cy="32" r="9.6" fill="G"/><path d="M32 23.6 C34.4 27 34.4 37 32 40.4 C29.6 37 29.6 27 32 23.6 Z" fill="K"/><path d="M32 2 V8.6 M14 7.6 L18 13 M50 7.6 L46 13 M32 62 V55.4" stroke="G" stroke-width="2.2" stroke-linecap="round"/>',
}



def footprint(cx, cy, k, turn):
    """A bare foot's print at (cx, cy), `k` its size, turned `turn` degrees."""
    return (
        f'<g transform="rotate({turn} {cx} {cy})">'
        f'<path d="M{cx} {cy - 9 * k} C{cx + 5 * k} {cy - 9 * k} {cx + 5.6 * k} {cy - 2 * k} {cx + 4.4 * k} {cy + 2 * k} '
        f'C{cx + 3.6 * k} {cy + 4.6 * k} {cx - 3.6 * k} {cy + 4.6 * k} {cx - 4.4 * k} {cy + 2 * k} '
        f'C{cx - 5.6 * k} {cy - 2 * k} {cx - 5 * k} {cy - 9 * k} {cx} {cy - 9 * k} Z" fill="G"/>'
        f'<ellipse cx="{cx}" cy="{cy + 8.6 * k}" rx="{3.6 * k}" ry="{3 * k}" fill="G"/></g>'
    )


# The orders a party is given (64), solid gold in the menu's manner.
ORDERS = {
    # Follow: footprints walking up and away.
    "follow": footprint(22, 46, 1.15, -12) + footprint(40, 32, 1.15, 10) + footprint(25, 15, 0.9, -12),
    # Wait: an hourglass in its frame, the sand run half through.
    "wait": '<path d="M14 6 H50 V11.4 H14 Z M14 52.6 H50 V58 H14 Z" fill="G"/>'
    '<path d="M18.6 11.4 H45.4 C45.4 21.4 37.4 26.6 34.6 32 C37.4 37.4 45.4 42.6 45.4 52.6 H18.6 C18.6 42.6 26.6 37.4 29.4 32 C26.6 26.6 18.6 21.4 18.6 11.4 Z" fill="none" stroke="G" stroke-width="2.6" stroke-linejoin="round"/>'
    '<path d="M24.6 19.6 H39.4 C38 23.4 34.6 26.4 32 29.6 C29.4 26.4 26 23.4 24.6 19.6 Z M22.6 50 C23.6 44.4 27.6 41.4 32 39.6 C36.4 41.4 40.4 44.4 41.4 50 Z" fill="G"/>'
    '<path d="M32 30.6 V38.6" stroke="G" stroke-width="1.4" stroke-linecap="round"/>',
    # Attack: two swords crossed.
    "attack": "".join(
        f'<g transform="rotate({a} 32 32)">'
        '<path d="M29.6 4 L32 1.4 L34.4 4 V40 H29.6 Z" fill="G"/>'
        '<path d="M32 5.6 V38" stroke="K" stroke-width="1.1"/>'
        '<path d="M21.4 40 H42.6 V44.2 H21.4 Z" fill="G"/>'
        '<path d="M30.2 44.2 H33.8 V54.4 H30.2 Z" fill="G"/>'
        '<circle cx="32" cy="57.6" r="3.6" fill="G"/></g>'
        for a in (-40, 40)
    ),
}


# The minimap's places, each set in a round gilt badge by the painter.
POI = {
    # Trade: a stack of coins, one standing beside it.
    "trade": '<ellipse cx="25" cy="52" rx="17" ry="6.6" fill="G"/><path d="M8 52 A17 6.6 0 0 0 42 52" fill="none" stroke="K" stroke-width="1.7"/><ellipse cx="25" cy="44.5" rx="17" ry="6.6" fill="G"/><path d="M8 44.5 A17 6.6 0 0 0 42 44.5" fill="none" stroke="K" stroke-width="1.7"/><ellipse cx="25" cy="37" rx="17" ry="6.6" fill="G"/><path d="M8 37 A17 6.6 0 0 0 42 37" fill="none" stroke="K" stroke-width="1.7"/>'
    '<circle cx="46" cy="25" r="13" fill="G"/><circle cx="46" cy="25" r="8.6" fill="none" stroke="K" stroke-width="1.9"/>'
    '<path d="M46 19.6 V30.4" stroke="K" stroke-width="2" stroke-linecap="round"/>',
    # The smith: an anvil on its foot, a hammer resting on its face.
    "smith": '<path d="M4 22 H44 C51 22 57 24 61 28 C55 29 50.6 31 47.4 34 C45.4 36 44.4 38.4 44.2 41 H36.6 L40.6 49 H48 V57 H16 V49 H23.4 L27.4 41 H24 C16.4 41 10.4 37 8.4 30.4 H4 Z" fill="G"/>'
    '<path d="M10 22 L36 7" stroke="G" stroke-width="4.2" stroke-linecap="round"/>'
    '<path d="M31 4 L41.4 2.4 L44 11 L34 13.6 Z" fill="G"/>'
    '<path d="M8.4 30.4 H44" stroke="K" stroke-width="1.6"/>',
    # The inn: a tankard with its foam and handle, two hoops round it.
    "inn": '<path d="M13 19 H43 V54 C43 57.4 40.6 60 37.2 60 H18.8 C15.4 60 13 57.4 13 54 Z" fill="G"/>'
    '<path d="M43 27 H50 C54.4 27 57 30 57 34.4 V41.6 C57 46 54.4 49 50 49 H43" fill="none" stroke="G" stroke-width="5"/>'
    '<path d="M11 19 C10 11 16.4 8 21 11.4 C23 5.6 31.6 4.4 34.6 9.8 C39 7 46.4 9.4 45 19 Z" fill="G"/>'
    '<path d="M13 30 H43 M13 47 H43" stroke="K" stroke-width="2"/>'
    '<path d="M21 34.6 V43" stroke="K" stroke-width="1.6" stroke-linecap="round"/>',
    # A notice board: a sheet pinned up askew, lines of writing on it.
    "notice": '<g transform="rotate(-6 32 32)"><path d="M13 8 H51 V58 H13 Z" fill="G"/>'
    '<path d="M19 22 H45 M19 29.6 H45 M19 37.2 H45 M19 44.8 H36" stroke="K" stroke-width="2.4" stroke-linecap="round"/>'
    '<path d="M37 47 L45 55" stroke="K" stroke-width="1.6"/>'
    '<circle cx="32" cy="9" r="5.2" fill="K"/><circle cx="32" cy="9" r="2.6" fill="G"/></g>',
    # A trainer: two swords crossed.
    "train": ORDERS["attack"],
    # A barrow: the long mound with its dark door, a standing stone over it.
    "barrow": '<path d="M2 53 H62" stroke="G" stroke-width="3" stroke-linecap="round"/>'
    '<path d="M5 51 C13 29 51 29 59 51 Z" fill="G"/>'
    '<path d="M27.6 51 V43.6 A4.4 4.4 0 0 1 36.4 43.6 V51 Z" fill="K"/>'
    '<path d="M15.6 36 L17.6 13 L24.4 12 L25.6 34 Z" fill="G"/>'
    '<path d="M19 18 L23 17.6" stroke="K" stroke-width="1.4"/>',
    # A den: a hill with a black mouth, fangs hanging in it.
    "den": '<path d="M3 57 C7 31 21 13 32 13 C43 13 57 31 61 57 Z" fill="G"/>'
    '<path d="M17 57 C17 40 23.6 31 32 31 C40.4 31 47 40 47 57 Z" fill="K"/>'
    '<path d="M24.4 33.6 L27.4 45.6 L30 31.6 Z M34 31.6 L36.6 45.6 L39.6 33.6 Z" fill="G"/>',
    # A cut: a cave mouth in the rock over the water's waves.
    "cut": '<path d="M6 46 C8 26 20 11 34 11 C48 11 58 27 58 46 Z" fill="G"/>'
    '<path d="M22 46 C22 34 27.6 27 34 27 C40.4 27 46 34 46 46 Z" fill="K"/>'
    '<path d="M4 52 C10 48 14 56 20 52 C26 48 30 56 36 52 C42 48 46 56 52 52 C56 49.4 58 53 60 52" fill="none" stroke="G" stroke-width="3.2" stroke-linecap="round"/>'
    '<path d="M10 59 C15 55.6 19 62 24 59 C29 55.6 33 62 38 59 C43 55.6 47 62 52 59" fill="none" stroke="G" stroke-width="2.6" stroke-linecap="round"/>',
    # A ruin: broken walls with a dark window, smoke curling off.
    "ruin": '<path d="M8 59 V30 L14 25 L18.6 32 L23 21 L28 30 V59 Z" fill="G"/>'
    '<path d="M33 59 V38 L39 33 L43.4 40 L48 35 L56 42 V59 Z" fill="G"/>'
    '<path d="M13.4 37.6 H22.6 V47.4 H13.4 Z" fill="K"/>'
    '<path d="M39.6 46 H48.4 V59 H39.6 Z" fill="K"/>'
    '<path d="M42 28 C35 21.6 46 17 39.4 7.4" fill="none" stroke="G" stroke-width="3" stroke-linecap="round"/>',
}


def glyph(shape, metal):
    defs = gold(64, "g") if metal == "line" else gold_flat(64, "g")
    body = (
        shape.replace('"G"', '"url(#g)"')
        .replace('"K"', '"#1a1408" stroke-opacity="0.62" fill-opacity="0.62"')
        .replace('"D"', f'"{DARK}"')
        .replace('"E"', '"#120d05"')
    )
    return svg(64, body, defs)


def flourish():
    """The title's ornament (640 x 80): a gold line from a central diamond to fine points at
    both ends, a scroll curling over and under it each side, small diamonds along it."""
    W, H, cy = 640, 80, 40
    def scroll(x0, up, reach, lift, w):
        """A scroll leaving the line at x0 outward (to the left), curling in on itself."""
        k = -1 if up else 1
        y = lambda d: cy + k * d
        return (
            f'<path d="M {x0} {cy} C {x0 - reach * 0.2} {y(lift * 0.9)}, {x0 - reach * 0.75} {y(lift * 1.15)}, '
            f'{x0 - reach} {y(lift * 0.55)} C {x0 - reach * 1.12} {y(lift * 0.2)}, {x0 - reach * 1.0} {y(-lift * 0.08)}, '
            f'{x0 - reach * 0.86} {y(lift * 0.12)} C {x0 - reach * 0.78} {y(lift * 0.26)}, {x0 - reach * 0.84} {y(lift * 0.42)}, '
            f'{x0 - reach * 0.92} {y(lift * 0.36)}" fill="none" stroke="url(#gh)" stroke-width="{w}" stroke-linecap="round"/>'
        )

    def leaf(x, up, size):
        k = -1 if up else 1
        return (
            f'<path d="M {x} {cy} C {x - size * 0.4} {cy + k * size * 0.5}, {x - size * 1.2} {cy + k * size * 0.7}, '
            f'{x - size * 1.6} {cy + k * size * 0.45} C {x - size * 1.1} {cy + k * size * 0.15}, {x - size * 0.5} {cy + k * size * 0.05}, {x} {cy} Z" fill="url(#gh)"/>'
        )

    half = f"""
<path d="M 300 {cy} L 200 {cy - 1.7} L 10 {cy} L 200 {cy + 1.7} Z" fill="url(#gh)"/>
{scroll(292, True, 58, 24, 2.6)}
{scroll(266, False, 50, 19, 2.2)}
{scroll(196, True, 34, 13, 1.6)}
{scroll(176, False, 30, 11, 1.5)}
{leaf(226, False, 12)}
{leaf(150, True, 9)}
<path d="{dia(206, cy, 4.6)}" fill="url(#gh)"/>
<path d="{dia(112, cy, 3.4)}" fill="url(#gh)"/>
<path d="{dia(60, cy, 2.2)}" fill="url(#gh)"/>"""
    body = (
        f"<g>{half}</g>"
        f'<g transform="translate({W} 0) scale(-1 1)">{half}</g>'
        f'<path d="{dia(320, cy, 21)}" fill="{DARK}" stroke="url(#gh)" stroke-width="3"/>'
        f'<path d="{dia(320, cy, 13)}" fill="none" stroke="url(#gh)" stroke-width="1.4"/>'
        f'<path d="{star4(320, cy, 9, 0.24)}" fill="url(#gh)"/>'
        f'<path d="{dia(320, cy - 30, 3)} {dia(320, cy + 30, 3)}" fill="url(#gh)"/>'
    )
    defs = (
        f'<linearGradient id="gh" gradientUnits="userSpaceOnUse" x1="0" y1="0" x2="{W}" y2="0">'
        '<stop offset="0" stop-color="#8e6c38"/><stop offset="0.3" stop-color="#e9cf93"/>'
        '<stop offset="0.5" stop-color="#fff4d2"/><stop offset="0.7" stop-color="#e9cf93"/>'
        '<stop offset="1" stop-color="#8e6c38"/></linearGradient>'
    )
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {W} {H}">\n'
        f"<defs>\n{defs}\n</defs>\n{body}\n</svg>\n"
    )


# -------------------------------------------------------------------------------- frames
# Nine-slice frames for the screens' furniture (style `Frame`): each piece's corners hold the
# ornament and its edges are uniform along their length, so they stretch to any size. The
# straight lines are one solid gold; only the corner ornaments carry the metal's gradient.

LINE = "#d4b77f"
BED = "#050403"


def mirror4(g, size):
    s = size
    return (
        f"<g>{g}</g>"
        f'<g transform="translate({s} 0) scale(-1 1)">{g}</g>'
        f'<g transform="translate(0 {s}) scale(1 -1)">{g}</g>'
        f'<g transform="translate({s} {s}) scale(-1 -1)">{g}</g>'
    )


def frame_svg(view, body, defs=""):
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {view} {view}" '
        f'width="{view}" height="{view}">\n<defs>\n{defs}\n</defs>\n{body}\n</svg>\n'
    )


def fade(name, x0, x1, y=0, alpha=1.0, color=LINE, vertical=False):
    """A gradient that brings `color` in from nothing at `x0` to `alpha` at `x1`."""
    a = f'x1="{x0}" y1="{y}" x2="{x1}" y2="{y}"' if not vertical else f'x1="{y}" y1="{x0}" x2="{y}" y2="{x1}"'
    return (
        f'<linearGradient id="{name}" gradientUnits="userSpaceOnUse" {a}>'
        f'<stop offset="0" stop-color="{color}" stop-opacity="0"/>'
        f'<stop offset="1" stop-color="{color}" stop-opacity="{alpha}"/></linearGradient>'
    )


def frame_panel():
    """A big panel (96, corners 40): an outer hairline, the gold line on a dark bed, an
    inner hairline; at each corner a heavy bracket, a gold diamond on the line's corner,
    scroll curls running off along both edges and a sparkle set inward."""
    S = 96
    defs = gold(40, "gc")
    curl = (
        "M31 7 C25 7 21.5 9.2 21.8 12.4 C22.1 15.2 25.6 15.4 25.6 13.2 "
        "M7 31 C7 25 9.2 21.5 12.4 21.8 C15.2 22.1 15.4 25.6 13.2 25.6"
    )
    corner = f"""
<path d="M2.5 27 V2.5 H27" fill="none" stroke="{BED}" stroke-width="3.8" opacity="0.8"/>
<path d="M2.5 27 V2.5 H27" fill="none" stroke="url(#gc)" stroke-width="1.9" stroke-linecap="square"/>
<path d="{curl}" fill="none" stroke="{BED}" stroke-width="2.6" opacity="0.7" stroke-linecap="round"/>
<path d="{curl}" fill="none" stroke="url(#gc)" stroke-width="1.1" stroke-linecap="round"/>
<path d="{dia(7, 7, 5.6)}" fill="url(#gc)" stroke="{BED}" stroke-width="1.6"/>
<path d="{dia(7, 7, 2.1)}" fill="#2a1f12"/>
<path d="{star4(17.5, 17.5, 4.4)}" fill="url(#gc)" stroke="{BED}" stroke-width="0.7"/>"""
    body = f"""
<rect x="2.5" y="2.5" width="{S - 5}" height="{S - 5}" fill="none" stroke="#c9a86a" stroke-opacity="0.32" stroke-width="0.8"/>
<rect x="7" y="7" width="{S - 14}" height="{S - 14}" fill="none" stroke="{BED}" stroke-opacity="0.75" stroke-width="3.4"/>
<rect x="7" y="7" width="{S - 14}" height="{S - 14}" fill="none" stroke="{LINE}" stroke-width="1.3"/>
<rect x="10.6" y="10.6" width="{S - 21.2}" height="{S - 21.2}" fill="none" stroke="#c9a86a" stroke-opacity="0.22" stroke-width="0.6"/>
{mirror4(corner, S)}"""
    return frame_svg(S, body, defs)


def frame_row():
    """A chosen row (64, corners 20): gold along the top and the foot that thins away to the
    right, a gold left edge with heavy brackets at its corners."""
    S = 64
    defs = gold(20, "gc") + fade("fr", 62, 44)
    run = lambda y: (
        f'<path d="M0 {y} H44" stroke="{BED}" stroke-opacity="0.6" stroke-width="2.6"/>'
        f'<path d="M0 {y} H44" stroke="#e6cc93" stroke-width="1.1"/>'
        f'<path d="M44 {y} H62" stroke="url(#fr)" stroke-width="1.1"/>'
    )
    bracket = (
        f'<path d="M1.6 15 V1.6 H15" fill="none" stroke="{BED}" stroke-width="4" opacity="0.7"/>'
        f'<path d="M1.6 15 V1.6 H15" fill="none" stroke="url(#gc)" stroke-width="2.4"/>'
    )
    body = f"""
{run(1.6)}{run(S - 1.6)}
<path d="M1.6 1.6 V{S - 1.6}" stroke="{BED}" stroke-opacity="0.6" stroke-width="3.2"/>
<path d="M1.6 1.6 V{S - 1.6}" stroke="#e6cc93" stroke-width="1.4"/>
<g>{bracket}</g><g transform="translate(0 {S}) scale(1 -1)">{bracket}</g>"""
    return frame_svg(S, body, defs)


def frame_rule():
    """A quiet row (64, corners 20): one gold hairline at its foot, thinning to nothing at
    both ends."""
    S = 64
    defs = fade("fl", 0, 20, alpha=0.5) + fade("fr", 64, 44, alpha=0.5)
    y = S - 0.8
    body = f"""
<path d="M0 {y} H20" stroke="url(#fl)" stroke-width="1"/>
<path d="M20 {y} H44" stroke="{LINE}" stroke-opacity="0.5" stroke-width="1"/>
<path d="M44 {y} H64" stroke="url(#fr)" stroke-width="1"/>"""
    return frame_svg(S, body, defs)


def frame_slot():
    """An item slot (48, corners 14): a gold hairline round it, gold ticks at its corners."""
    S = 48
    tick = f'<path d="M1.2 10 V1.2 H10" fill="none" stroke="#e0c58c" stroke-width="1.6"/>'
    body = f"""
<rect x="1.2" y="1.2" width="{S - 2.4}" height="{S - 2.4}" fill="none" stroke="{LINE}" stroke-opacity="0.3" stroke-width="0.8"/>
{mirror4(tick, S)}"""
    return frame_svg(S, body)


def frame_button():
    """A button (48, corners 14): a gold line on a dark bed, a small diamond at each corner."""
    S = 48
    defs = gold(14, "gc")
    corner = f'<path d="{dia(2.6, 2.6, 2.6)}" fill="url(#gc)" stroke="{BED}" stroke-width="0.8"/>'
    body = f"""
<rect x="2.6" y="2.6" width="{S - 5.2}" height="{S - 5.2}" fill="none" stroke="{BED}" stroke-opacity="0.6" stroke-width="2.6"/>
<rect x="2.6" y="2.6" width="{S - 5.2}" height="{S - 5.2}" fill="none" stroke="{LINE}" stroke-opacity="0.9" stroke-width="1"/>
{mirror4(corner, S)}"""
    return frame_svg(S, body, defs)


def frame_tab():
    """A chosen tab (48, corners 16): a gold rule along its foot ending in a diamond at each
    end."""
    S = 48
    defs = gold(16, "gc")
    y = S - 3
    end = (
        f'<path d="M8 {y} H16" stroke="{BED}" stroke-opacity="0.6" stroke-width="2.8"/>'
        f'<path d="M8 {y} H16" stroke="#e6cc93" stroke-width="1.3"/>'
        f'<path d="{dia(6, y, 2.8)}" fill="url(#gc)" stroke="{BED}" stroke-width="0.8"/>'
    )
    body = f"""
<path d="M16 {y} H32" stroke="{BED}" stroke-opacity="0.6" stroke-width="2.8"/>
<path d="M16 {y} H32" stroke="#e6cc93" stroke-width="1.3"/>
<g>{end}</g><g transform="translate({S} 0) scale(-1 1)">{end}</g>"""
    return frame_svg(S, body, defs)


def frame_band():
    """The conversation's rules (96, corners 44): a gold line along the top and the foot
    with a hairline beside it; toward each end a diamond, and past it the line thins away.
    No sides: the words sit between two rules over the scene's shade."""
    S = 96
    defs = gold(44, "gc") + fade("fi", 4, 32, alpha=0.75)
    def run(y, side):
        h = y + 3.6 * side
        return (
            f'<path d="M4 {y} H31" stroke="url(#fi)" stroke-width="1"/>'
            f'<path d="M36 {y} H44" stroke="{BED}" stroke-opacity="0.6" stroke-width="3"/>'
            f'<path d="M36 {y} H44" stroke="{LINE}" stroke-width="1.3"/>'
            f'<path d="{dia(34, y, 3.4)}" fill="url(#gc)" stroke="{BED}" stroke-width="0.9"/>'
            f'<path d="M40 {h} H44" stroke="#c9a86a" stroke-opacity="0.3" stroke-width="0.6"/>'
        )
    mid = lambda y, side: (
        f'<path d="M44 {y} H52" stroke="{BED}" stroke-opacity="0.6" stroke-width="3"/>'
        f'<path d="M44 {y} H52" stroke="{LINE}" stroke-width="1.3"/>'
        f'<path d="M44 {y + 3.6 * side} H52" stroke="#c9a86a" stroke-opacity="0.3" stroke-width="0.6"/>'
    )
    end = run(5, 1) + run(S - 5, -1)
    body = f"""
{mid(5, 1)}{mid(S - 5, -1)}
<g>{end}</g><g transform="translate({S} 0) scale(-1 1)">{end}</g>"""
    return frame_svg(S, body, defs)


FRAMES = {
    "gframe_panel": frame_panel,
    "gframe_row": frame_row,
    "gframe_rule": frame_rule,
    "gframe_slot": frame_slot,
    "gframe_button": frame_button,
    "gframe_tab": frame_tab,
    "gframe_band": frame_band,
}


# ------------------------------------------------------------------------------ body figure

# The wounds screen's figure, seen from the front (its right on the left), in a 300 x 545
# box: one plate per body zone. Each zone gets three pictures cut to its own box plus
# BODY_M on every side: `fill` (white, shaded; the game tints it by the wound), `edge` (its
# outline) and `glow` (a soft halo, shown while it bleeds).
BODY_M = 10
BODY = {
    "head": ("ellipse", (150, 42, 29, 36)),
    "neck": ("poly", [(138, 80), (162, 80), (166, 103), (134, 103)], 5),
    "chest": ("poly", [(108, 106), (192, 106), (212, 116), (206, 160), (198, 200),
                       (102, 200), (94, 160), (88, 116)], 12),
    "belly": ("poly", [(103, 204), (197, 204), (198, 236), (206, 272), (94, 272),
                       (102, 236)], 10),
    "upper_arm_r": ("poly", [(66, 112), (85, 112), (89, 130), (82, 206), (58, 204),
                             (60, 130)], 11),
    "forearm_r": ("poly", [(57, 210), (82, 210), (77, 256), (71, 298), (50, 296),
                           (52, 256)], 10),
    "hand_r": ("poly", [(48, 302), (70, 302), (74, 322), (68, 344), (56, 350), (44, 340),
                        (42, 318)], 7),
    "thigh_r": ("poly", [(96, 278), (148, 278), (146, 330), (142, 382), (108, 382),
                         (100, 330)], 12),
    "knee_r": ("poly", [(108, 386), (142, 386), (144, 402), (140, 418), (110, 418),
                        (106, 402)], 9),
    "shin_r": ("poly", [(108, 422), (142, 422), (140, 470), (136, 510), (144, 530),
                        (144, 540), (108, 540), (106, 532), (114, 510), (110, 470)], 6),
}
for _z in list(BODY):
    if _z.endswith("_r"):
        _k, _pts, _r = BODY[_z]
        BODY[_z[:-2] + "_l"] = (_k, [(300 - x, y) for x, y in reversed(_pts)], _r)


def rounded_poly(pts, r):
    """A closed path through `pts` with each corner rounded by up to `r`."""
    n = len(pts)
    out = []
    for i in range(n):
        p0, p1, p2 = pts[i - 1], pts[i], pts[(i + 1) % n]
        def toward(a, b, d):
            dx, dy = b[0] - a[0], b[1] - a[1]
            ln = max((dx * dx + dy * dy) ** 0.5, 1e-6)
            d = min(d, ln * 0.45)
            return (a[0] + dx / ln * d, a[1] + dy / ln * d)
        a = toward(p1, p0, r)
        b = toward(p1, p2, r)
        out.append((a, p1, b))
    d = f"M{out[0][2][0]:.2f} {out[0][2][1]:.2f}"
    for i in range(1, n + 1):
        a, c, b = out[i % n]
        d += f" L{a[0]:.2f} {a[1]:.2f} Q{c[0]:.2f} {c[1]:.2f} {b[0]:.2f} {b[1]:.2f}"
    return d + " Z"


def body_shape(spec):
    """The zone's path and its box (x, y, w, h) in figure units."""
    if spec[0] == "ellipse":
        cx, cy, rx, ry = spec[1]
        d = (f"M{cx - rx} {cy} A{rx} {ry} 0 1 1 {cx + rx} {cy} "
             f"A{rx} {ry} 0 1 1 {cx - rx} {cy} Z")
        return d, (cx - rx, cy - ry, 2 * rx, 2 * ry)
    _, pts, r = spec
    xs = [p[0] for p in pts]
    ys = [p[1] for p in pts]
    return rounded_poly(pts, r), (min(xs), min(ys), max(xs) - min(xs), max(ys) - min(ys))


def body_svg(spec, kind):
    d, (x, y, w, h) = body_shape(spec)
    m = BODY_M
    vx, vy, vw, vh = x - m, y - m, w + 2 * m, h + 2 * m
    head = (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{vx} {vy} {vw} {vh}" '
            f'width="{vw}" height="{vh}">\n')
    if kind == "fill":
        defs = (f'<linearGradient id="s" gradientUnits="userSpaceOnUse" x1="{x}" y1="{y}" '
                f'x2="{x + w * 0.35}" y2="{y + h}"><stop offset="0" stop-color="#ffffff"/>'
                '<stop offset="0.55" stop-color="#d9d9d9"/><stop offset="1" '
                'stop-color="#9a9a9a"/></linearGradient>')
        body = (f'<path d="{d}" fill="url(#s)"/>'
                f'<path d="{d}" fill="none" stroke="#000000" stroke-opacity="0.35" '
                'stroke-width="3"/>')
    elif kind == "edge":
        defs = ""
        body = (f'<path d="{d}" fill="none" stroke="#ffffff" stroke-width="1.6" '
                'stroke-linejoin="round"/>')
    else:
        defs = blur("b", 4.5)
        body = f'<path d="{d}" fill="#ffffff" filter="url(#b)"/>'
    return head + f"<defs>{defs}</defs>\n{body}\n</svg>\n"


def body_table():
    """The zones' boxes as body.rs's PARTS table wants them."""
    rows = []
    for z, spec in BODY.items():
        _, (x, y, w, h) = body_shape(spec)
        rows.append(f'("{z}", [{x:.1f}, {y:.1f}, {w:.1f}, {h:.1f}])')
    return rows


def gem_fill():
    """A cut gem, facets in greys (the game tints it by the enchantment's colour)."""
    c, r, t = 32, 25, 10
    top, rt, bot, lt = (c, c - r), (c + r, c), (c, c + r), (c - r, c)
    tt, tr, tb, tl = (c, c - t), (c + t, c), (c, c + t), (c - t, c)
    def poly(pts, fill):
        return ('<path d="M' + " L".join(f"{x} {y}" for x, y in pts)
                + f' Z" fill="{fill}"/>')
    body = "".join([
        poly([top, rt, tr, tt], "#e6e6e6"),
        poly([rt, bot, tb, tr], "#8a8a8a"),
        poly([bot, lt, tl, tb], "#b4b4b4"),
        poly([lt, top, tt, tl], "#ffffff"),
        poly([tt, tr, tb, tl], "#f2f2f2"),
        f'<path d="M{c - 6} {c - 3} L{c - 2} {c - 7}" stroke="#ffffff" stroke-width="2" '
        'stroke-linecap="round"/>',
    ])
    return svg(64, body)


def gem_socket():
    """The gilt setting a gem sits in: a dark diamond in a double gold line."""
    defs = gold(64)
    body = (f'<path d="{dia(32, 32, 29)}" fill="#0d0a06" fill-opacity="0.85" stroke="url(#gold)" '
            'stroke-width="2.2" stroke-linejoin="round"/>'
            f'<path d="{dia(32, 32, 24.5)}" fill="none" stroke="#d4b77f" stroke-opacity="0.45" '
            'stroke-width="1"/>')
    return svg(64, body, defs)


def write(root, rel, text):
    path = os.path.join(root, rel)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8") as f:
        f.write(text)
    print("wrote", path)


def main():
    root = sys.argv[1] if len(sys.argv) > 1 else HERE
    write(root, "portraits/hood.svg", portrait_hood())
    write(root, "portraits/hood_ink.svg", portrait_hood_ink())
    write(root, "icons/gilt_portrait_frame.svg", portrait_frame())
    write(root, "icons/gilt_ring.svg", map_ring())
    write(root, "icons/gilt_marker.svg", marker(True))
    write(root, "icons/gilt_quest.svg", marker(False))
    write(root, "icons/gilt_bullet_ring.svg", bullet("ring"))
    write(root, "icons/gilt_bullet_diamond.svg", bullet("diamond"))
    write(root, "icons/gilt_tick.svg", tick())
    write(root, "icons/gilt_flourish.svg", flourish())
    for name, shape in GLYPHS.items():
        write(root, f"icons/gilt_{name}.svg", glyph(shape, "flat"))
    for name, shape in STATUS.items():
        write(root, f"icons/gilt_status_{name}.svg", glyph(shape, "line"))
    for name, shape in NEEDS.items():
        write(root, f"icons/gilt_need_{name}.svg", glyph(shape, "line"))
    for name, shape in SPELLS.items():
        write(root, f"icons/gilt_spell_{name}.svg", glyph(shape, "flat"))
    for name, shape in ORDERS.items():
        write(root, f"icons/gilt_order_{name}.svg", glyph(shape, "flat"))
    for name, shape in POI.items():
        write(root, f"icons/gilt_poi_{name}.svg", glyph(shape, "flat"))
    for name, make in FRAMES.items():
        write(root, f"frames/{name}.svg", make())
    write(root, "icons/gilt_gem_fill.svg", gem_fill())
    write(root, "icons/gilt_gem_socket.svg", gem_socket())
    for zone, spec in BODY.items():
        for kind in ("fill", "edge", "glow"):
            write(root, f"icons/gilt_body_{zone}_{kind}.svg", body_svg(spec, kind))
    if os.environ.get("GILT_BODY_TABLE"):
        print("\n".join(body_table()))


if __name__ == "__main__":
    main()
