#!/usr/bin/env python3
"""Generates presets/*.json (the built-in Lumen presets).

Presets are plain scene files: the Rust binary embeds them and the Python fallback reads them,
so both renderers share one source of truth. Edit here, then run:  python3 tools/gen_presets.py
"""
import json, math, os

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "presets")
PRESETS = {}


def preset(name):
    def deco(fn):
        PRESETS[name] = fn
        return fn
    return deco


def L(t, **kw):
    d = {"type": t}
    d.update(kw)
    return d


# --------------------------------------------------------------------------- wallpapers (2D)

@preset("mountain-lake-sunset")
def _():
    return dict(
        description="Low-poly mountains at sunset mirrored in a still lake",
        tags=["landscape", "mountains", "lake", "sunset", "low-poly", "calm"],
        palette="ember-dusk", palettes=["ember-dusk", "golden-hour", "ocean-dusk", "sakura-pastel", "polar-aurora"],
        size="desktop", seed=7,
        layers=[
            L("sky", stops=[[0, "@sky_top"], [0.55, "@sky_mid"], [1, "@horizon"]], span=[0, 0.6]),
            L("glow", x=0.5, y=0.56, radius=0.55, color="@glow", strength=0.45, squash=0.45),
            L("stars", count=260, y0=0, y1=0.3, size=0.9, fade=0.9, twinkle=0.0),
            L("sun", x=0.5, y=0.535, radius=0.06, color="@sun", glow=5, glow_strength=0.55),
            L("clouds", y0=0.12, y1=0.42, coverage=0.32, softness=0.1, scale=0.7, stretch=5.5,
              color="mix(@glow,@highlight,0.4)", shade="mix(@sky_mid,@sky_top,0.3)", light_x=0.5, light_y=0.55, density=0.75, edge_glow=0.4),
            L("ridge", style="lowpoly", y=0.6, amplitude=0.16, scale=0.55, facet=0.05, color="mix(@far,@horizon,0.35)",
              light=0.4, light_x=0.5, haze=0.25, haze_color="@horizon", seed=1),
            L("ridge", style="lowpoly", y=0.6, amplitude=0.2, scale=0.75, facet=0.06, color="@mid", color_bottom="@near",
              light=0.55, light_x=0.5, peak={"x": 0.3, "height": 0.85, "width": 0.22}, rim=0.25, rim_color="@glow", seed=2),
            L("ridge", style="lowpoly", y=0.6, amplitude=0.12, scale=0.5, facet=0.055, color="@near", color_bottom="@ink",
              light=0.45, light_x=0.5, peak={"x": 0.82, "height": 0.6, "width": 0.18}, seed=3),
            L("forest", y=0.603, height=0.03, density=60, color="@ink", undulation=0.004, seed=4),
            L("water", y=0.6, color="@water", color_far="mix(@horizon,@water,0.3)", reflect=0.8, ripple=0.5, streaks=0.35,
              sun_x=0.5, glitter=0.5, glitter_width=0.6, darken=0.35),
            L("fog", y=0.6, height=0.025, color="@horizon", density=0.35, wisps=0.5),
        ],
        post=dict(vignette=0.3, grain=0.012, bloom=0.18, bloom_threshold=0.7, saturation=1.05, contrast=0.05),
    )


@preset("synthwave-horizon")
def _():
    return dict(
        description="Retro synthwave: striped sun over neon mountains and an endless grid",
        tags=["synthwave", "retro", "80s", "neon", "outrun", "grid"],
        palette="neon-synth", palettes=["neon-synth", "lava-noir", "midnight-teal", "deep-cosmos"],
        size="desktop", seed=3,
        layers=[
            L("sky", stops=[[0, "@sky_top"], [0.6, "@sky_mid"], [1, "mix(@horizon,@sky_mid,0.35)"]], span=[0, 0.62]),
            L("stars", count=420, y0=0, y1=0.45, size=1.0, fade=1.0, twinkle=0.04),
            L("glow", x=0.5, y=0.6, radius=0.7, color="@glow", strength=0.35, squash=0.35),
            L("sun", x=0.5, y=0.43, radius=0.2, color="@sun", color_bottom="@glow", bands=7, band_start=0.48,
              glow=2.5, glow_strength=0.45, glow_color="@glow"),
            L("ridge", style="jagged", y=0.62, amplitude=0.15, scale=0.55, roughness=0.5, octaves=5, color="@far",
              color_bottom="@near", light=0.6, light_x=0.5, rim=1.1, rim_color="@accent", seed=11,
              peak={"x": 0.18, "height": 0.5, "width": 0.12}),
            L("ridge", style="jagged", y=0.62, amplitude=0.07, scale=0.35, color="@near", color_bottom="@ink",
              light=0.5, rim=0.8, rim_color="@accent2", seed=12, peak={"x": 0.84, "height": 0.7, "width": 0.1}),
            L("grid", y=0.62, color="@accent2", floor="@ink", floor_far="mix(@sky_mid,@ink,0.5)", spacing=1.0, width=1.4, glow=0.8),
            L("glow", x=0.5, y=0.62, radius=0.6, color="@accent2", strength=0.25, squash=0.05),
        ],
        post=dict(vignette=0.35, grain=0.015, bloom=0.4, bloom_threshold=0.6, bloom_radius=0.012, saturation=1.1),
    )


@preset("aurora-peaks")
def _():
    return dict(
        description="Northern lights over snowy peaks, mirrored in a frozen lake",
        tags=["aurora", "night", "snow", "mountains", "stars", "nordic"],
        palette="polar-aurora", palettes=["polar-aurora", "midnight-teal", "deep-cosmos"],
        size="desktop", seed=21,
        layers=[
            L("sky", stops=[[0, "@sky_top"], [0.7, "@sky_mid"], [1, "@horizon"]], span=[0, 0.7]),
            L("stars", count=1100, y0=0, y1=0.65, size=1.0, fade=0.7, twinkle=0.03),
            L("aurora", y=0.4, height=0.34, color="@accent", color_top="@accent2", intensity=0.95, ribbons=2, sway=0.09, rays=0.7),
            L("ridge", style="jagged", y=0.68, amplitude=0.2, scale=0.45, color="@far", color_bottom="@mid", light=0.55, light_x=0.3,
              snow={"line": 0.4, "color": "mix(@ground,@accent,0.12)", "amount": 1.2}, haze=0.15, haze_color="@horizon", seed=31),
            L("ridge", style="jagged", y=0.7, amplitude=0.27, scale=0.6, color="@mid", color_bottom="@near", light=0.6, light_x=0.3,
              peak={"x": 0.66, "height": 0.7, "width": 0.16}, snow={"line": 0.35, "color": "@ground", "amount": 1.4}, seed=32),
            L("forest", y=0.715, height=0.05, density=40, color="@ink", undulation=0.006, seed=33),
            L("water", y=0.72, color="@water", color_far="@sky_mid", reflect=0.85, ripple=0.35, streaks=0.2, darken=0.4),
            L("fog", y=0.715, height=0.012, color="mix(@accent,@horizon,0.6)", density=0.25, wisps=0.6),
        ],
        post=dict(vignette=0.3, grain=0.014, bloom=0.3, bloom_threshold=0.5, saturation=1.05),
    )


@preset("ringed-planet")
def _():
    return dict(
        description="A ringed gas giant and its moon against a glowing nebula",
        tags=["space", "planet", "rings", "nebula", "sci-fi", "stars"],
        palette="deep-cosmos", palettes=["deep-cosmos", "midnight-teal", "lava-noir", "neon-synth"],
        size="desktop", seed=5,
        layers=[
            L("sky", stops=[[0, "@sky_top"], [0.6, "@sky_mid"], [1, "@sky_top"]]),
            L("nebula", x=0.35, y=0.5, angle=-28, width=0.22, length=0.85, colors=["@glow", "@accent", "@accent2"],
              intensity=0.65, scale=1.3, dust=0.55),
            L("stars", count=1300, y0=0, y1=1, size=1.0, fade=0.0, twinkle=0.03),
            L("planet", x=0.64, y=0.5, radius=0.24, colors=["mix(@mid,@glow,0.4)", "mix(@accent,@glow,0.45)", "@accent", "mix(@highlight,@accent,0.5)"],
              light=[-0.75, -0.25, 0.6], atmosphere="@accent2", atmosphere_strength=0.7, bands=8, turbulence=0.35,
              rings={"inner": 1.32, "outer": 2.15, "tilt": 13, "angle": -14, "color": "mix(@highlight,@accent,0.3)", "color2": "@glow", "opacity": 0.8}),
            L("sun", x=0.2, y=0.27, radius=0.028, color="#cfc8de", glow=2.0, glow_strength=0.12, glow_color="@accent2", style="moon"),
        ],
        post=dict(vignette=0.35, grain=0.012, bloom=0.2, bloom_threshold=0.6),
    )


@preset("paper-dunes")
def _():
    return dict(
        description="Layered paper-cut desert dunes under a soft sun",
        tags=["desert", "dunes", "minimal", "paper", "warm", "calm"],
        palette="desert-gold", palettes=["desert-gold", "sakura-pastel", "ocean-dusk", "golden-hour", "monochrome-ink"],
        size="desktop", seed=12,
        layers=[
            L("sky", stops=[[0, "@sky_mid"], [0.7, "@horizon"], [1, "@highlight"]], span=[0, 0.6]),
            L("sun", x=0.68, y=0.34, radius=0.11, color="@highlight", glow=3.5, glow_strength=0.3, glow_color="@glow"),
            L("ridge", style="dunes", y=0.56, amplitude=0.1, scale=0.9, color="@far", color_bottom="mix(@far,@mid,0.4)", light=0.35, light_x=0.7, shadow=0.25, shadow_size=0.02, seed=1),
            L("ridge", style="dunes", y=0.66, amplitude=0.12, scale=0.8, color="mix(@far,@mid,0.5)", color_bottom="@mid", light=0.45, light_x=0.7, shadow=0.28, shadow_size=0.025, seed=2),
            L("ridge", style="dunes", y=0.77, amplitude=0.13, scale=0.7, color="@mid", color_bottom="mix(@mid,@near,0.6)", light=0.5, light_x=0.7, shadow=0.3, shadow_size=0.03, seed=3),
            L("ridge", style="dunes", y=0.9, amplitude=0.14, scale=0.65, color="@near", color_bottom="mix(@near,@ground,0.6)", light=0.55, light_x=0.7, shadow=0.32, shadow_size=0.035, seed=4),
            L("ridge", style="dunes", y=1.02, amplitude=0.12, scale=0.6, color="@ground", color_bottom="@ink", light=0.5, light_x=0.7, shadow=0.35, shadow_size=0.04, seed=5),
        ],
        post=dict(vignette=0.18, grain=0.02, contrast=0.04),
    )


@preset("ocean-dusk")
def _():
    return dict(
        description="Calm ocean at dusk with a glittering path of sunlight",
        tags=["ocean", "sea", "dusk", "sunset", "waves", "calm"],
        palette="ocean-dusk", palettes=["ocean-dusk", "ember-dusk", "golden-hour", "sakura-pastel"],
        size="desktop", seed=9,
        layers=[
            L("sky", stops=[[0, "@sky_top"], [0.55, "@sky_mid"], [0.92, "@horizon"], [1, "mix(@horizon,@sun,0.4)"]], span=[0, 0.58]),
            L("glow", x=0.5, y=0.57, radius=0.6, color="@glow", strength=0.4, squash=0.3),
            L("clouds", y0=0.12, y1=0.52, coverage=0.5, softness=0.09, scale=0.9, stretch=6, color="mix(@glow,@highlight,0.5)",
              shade="mix(@sky_mid,@sky_top,0.4)", light_x=0.5, light_y=0.62, density=0.85, edge_glow=0.6),
            L("sun", x=0.5, y=0.55, radius=0.06, color="@sun", glow=6, glow_strength=0.6),
            L("ridge", style="hills", y=0.58, amplitude=0.035, scale=0.25, color="mix(@far,@horizon,0.2)", light=0.0, haze=0.2, seed=8,
              peak={"x": 0.13, "height": 1.0, "width": 0.07}),
            L("water", y=0.58, color="@water", color_far="mix(@horizon,@sky_mid,0.35)", reflect=0.65, ripple=1.0, streaks=0.6,
              waves=0.8, sun_x=0.5, glitter=0.9, glitter_width=0.8, darken=0.45),
        ],
        post=dict(vignette=0.3, grain=0.012, bloom=0.22, bloom_threshold=0.65),
    )


@preset("misty-forest")
def _():
    return dict(
        description="Layers of pine forest fading into morning mist",
        tags=["forest", "fog", "mist", "morning", "nature", "calm"],
        palette="forest-mist", palettes=["forest-mist", "monochrome-ink", "alpine-morning", "polar-aurora", "sakura-pastel"],
        size="desktop", seed=4,
        layers=[
            L("sky", stops=[[0, "@sky_top"], [0.6, "@sky_mid"], [1, "@horizon"]]),
            L("sun", x=0.72, y=0.3, radius=0.05, color="@sun", glow=8, glow_strength=0.35),
            L("ridge", style="smooth", y=0.5, amplitude=0.12, scale=0.8, color="mix(@far,@horizon,0.45)", light=0.0, seed=2),
            L("forest", y=0.5, height=0.07, density=40, color="mix(@far,@horizon,0.35)", undulation=0.03, seed=11),
            L("fog", y=0.52, height=0.06, color="@horizon", density=0.7, wisps=0.5, seed=1),
            L("forest", y=0.6, height=0.09, density=30, color="@far", undulation=0.03, seed=12),
            L("fog", y=0.62, height=0.06, color="@horizon", density=0.6, wisps=0.5, seed=2),
            L("forest", y=0.71, height=0.12, density=22, color="@mid", undulation=0.03, seed=13),
            L("fog", y=0.74, height=0.06, color="@horizon", density=0.5, wisps=0.5, seed=3),
            L("forest", y=0.84, height=0.17, density=15, color="@near", undulation=0.03, seed=14),
            L("fog", y=0.88, height=0.05, color="@horizon", density=0.35, wisps=0.5, seed=4),
            L("forest", y=1.0, height=0.26, density=9, color="@ground", undulation=0.02, jitter=0.8, seed=15),
        ],
        post=dict(vignette=0.22, grain=0.015, contrast=0.04),
    )


@preset("bauhaus-sun")
def _():
    # 1600x1000 composition, content kept inside the centre so phone crops stay balanced
    ink, red, blue, navy, mustard, paper = "@ink", "@accent2", "@mid", "@far", "@accent", "@highlight"
    items = [
        {"shape": "rect", "x": 0, "y": 640, "w": 1600, "h": 360, "fill": "mix(@sky_mid,@horizon,0.5)"},
        {"shape": "circle", "cx": 940, "cy": 430, "r": 210, "fill": red},
        {"shape": "path", "d": "M 560 640 A 0 0 0 0 0 0 0", "fill": navy} if False else
        {"shape": "polygon", "points": [[560 + 240 * math.cos(math.pi + i * math.pi / 48), 640 + 240 * math.sin(math.pi + i * math.pi / 48)] for i in range(49)], "fill": navy},
        {"shape": "polygon", "points": [[1060, 640], [1060, 400]] + [[1060 + 240 * math.cos(-math.pi / 2 + i * math.pi / 96), 640 + 240 * math.sin(-math.pi / 2 + i * math.pi / 96)] for i in range(49)], "fill": mustard},
        {"shape": "rect", "x": 300, "y": 640, "w": 1000, "h": 16, "fill": ink},
        {"shape": "rect", "x": 720, "y": 190, "w": 14, "h": 450, "fill": ink},
        {"shape": "ring", "cx": 520, "cy": 300, "r": 70, "width": 14, "fill": ink},
        {"shape": "rect", "x": 1150, "y": 690, "w": 150, "h": 150, "fill": blue},
        {"shape": "arc", "cx": 1300, "cy": 260, "r": 90, "start": 90, "end": 270, "stroke": {"color": ink, "width": 14}},
    ]
    for i in range(5):
        for j in range(3):
            items.append({"shape": "circle", "cx": 380 + i * 38, "cy": 720 + j * 38, "r": 7, "fill": ink})
    items += [
        {"shape": "line", "points": [[820, 860], [1080, 860]], "stroke": {"color": red, "width": 14}},
        {"shape": "polygon", "points": [[470, 470], [600, 470], [535, 360]], "fill": mustard},
    ]
    return dict(
        description="Minimal Bauhaus composition: sun, arches and lines on paper",
        tags=["bauhaus", "geometric", "minimal", "abstract", "graphic", "modern"],
        palette="bauhaus-classic", palettes=["bauhaus-classic", "monochrome-ink", "desert-gold", "sakura-pastel"],
        size="desktop", seed=1,
        layers=[
            L("fill", color="@sky_top"),
            L("shapes", viewbox=[1600, 1000], fit="cover", items=items, shadow={"dx": 0, "dy": 6, "blur": 10, "color": "@ink", "opacity": 0.18}),
        ],
        post=dict(vignette=0.12, grain=0.03, tonemap="none"),
    )


# --------------------------------------------------------------------------- 3D

@preset("glass-sculpture")
def _():
    return dict(
        description="Studio still life: glass orb, chrome torus and gold block (path traced)",
        tags=["3d", "abstract", "glass", "chrome", "studio", "minimal", "premium"],
        palette="sakura-pastel", palettes=["sakura-pastel", "arctic-glass", "desert-gold", "monochrome-ink", "midnight-teal"],
        size="desktop", seed=2,
        layers=[
            L("render3d",
              camera={"position": [0, 1.5, 7.2], "target": [0, 0.75, 0], "fov": 30, "aperture": 0.06},
              sky={"kind": "gradient", "zenith": "shade(@shadow,0.5)", "horizon": "mix(@near,@shadow,0.3)", "ground": "@near", "intensity": 0.6,
                   "sun": True, "sun_color": "@sun", "sun_intensity": 2.8, "sun_elevation": 45, "sun_azimuth": 140, "sun_size": 5},
              materials={
                  "floor": {"kind": "diffuse", "color": "mix(@mid,@near,0.3)"},
                  "glass": {"kind": "glass", "color": "mix(@glow,@highlight,0.5)", "ior": 1.5, "roughness": 0.0, "density": 0.25},
                  "chrome": {"kind": "metal", "color": "#e6e9ee", "roughness": 0.06},
                  "gold": {"kind": "metal", "color": "#f5c15a", "roughness": 0.18},
                  "accent": {"kind": "plastic", "color": "@accent", "roughness": 0.35},
                  "coral": {"kind": "plastic", "color": "@accent2", "roughness": 0.5},
              },
              objects=[
                  {"shape": "plane", "material": "floor"},
                  {"shape": "sphere", "radius": 0.85, "position": [-0.75, 0.85, 0.2], "material": "glass"},
                  {"shape": "torus", "major": 0.62, "minor": 0.2, "position": [1.05, 0.82, -0.55], "rotate": [80, 25, 0], "material": "chrome"},
                  {"shape": "round_box", "size": [0.7, 0.7, 0.7], "radius": 0.08, "position": [0.35, 0.35, 0.75], "rotate": [0, 30, 0], "material": "gold"},
                  {"shape": "sphere", "radius": 0.3, "position": [-1.9, 0.3, 0.9], "material": "accent"},
                  {"shape": "cylinder", "radius": 0.3, "height": 1.5, "position": [0.2, 0.75, -1.6], "material": "coral"},
              ],
              lights=[
                  {"kind": "rect", "position": [-3.5, 4.0, 3.0], "target": [0, 0.5, 0], "size": [3, 3], "color": "#ffffff", "intensity": 3.0},
                  {"kind": "rect", "position": [3.5, 2.5, -3.0], "target": [0, 0.8, 0], "size": [2, 4], "color": "@glow", "intensity": 4.0},
                  {"kind": "rect", "position": [0, 3.0, -5.0], "target": [0, 1.0, 0], "size": [6, 1.2], "color": "@accent2", "intensity": 2.0},
              ],
              fog={"density": 0.07, "color": "mix(@near,@shadow,0.3)", "sun_scatter": 0.0},
              spp=128, preview_spp=16, bounces=8, exposure=0.1),
        ],
        post=dict(vignette=0.15, grain=0.008, tonemap="none"),
    )


@preset("floating-island")
def _():
    return dict(
        description="A low-poly floating island with pine trees drifting above the clouds (3D + 2D sky)",
        tags=["3d", "fantasy", "island", "floating", "low-poly", "clouds", "game"],
        palette="golden-hour", palettes=["golden-hour", "alpine-morning", "sakura-pastel", "ember-dusk", "retro-game"],
        size="desktop", seed=8,
        layers=[
            L("sky", stops=[[0, "@sky_top"], [0.6, "@sky_mid"], [1, "@horizon"]]),
            L("sun", x=0.8, y=0.24, radius=0.045, color="@sun", glow=7, glow_strength=0.45),
            L("clouds", y0=0.05, y1=0.4, coverage=0.3, softness=0.1, scale=0.9, stretch=4, color="@highlight", shade="mix(@sky_mid,@sky_top,0.4)",
              light_x=0.8, light_y=0.24, density=0.7, edge_glow=0.3, seed=1),
            L("clouds", y0=0.6, y1=1.0, coverage=0.55, softness=0.1, scale=0.6, stretch=2.6, color="@highlight", shade="mix(@horizon,@sky_mid,0.5)",
              light_x=0.8, light_y=0.2, density=0.95, edge_glow=0.2, seed=2),
            L("render3d", transparent=True,
              camera={"position": [0, 0.9, 9.5], "target": [0, -0.25, 0], "fov": 30},
              sky={"kind": "physical", "zenith": "@sky_top", "horizon": "@horizon", "ground": "mix(@horizon,@sky_mid,0.5)", "intensity": 0.9,
                   "sun_color": "@sun", "sun_intensity": 3.2, "sun_elevation": 32, "sun_azimuth": 235, "sun_size": 3},
              materials={"land": {"kind": "diffuse", "color": "#ffffff"}, "stone": {"kind": "diffuse", "color": "#8d8790"}},
              objects=[
                  {"shape": "island", "radius": 2.0, "height": 0.35, "depth": 2.4, "seed": 3, "trees": 9, "rocks": 4, "tree_style": "mixed", "material": "land",
                   "colors": {"grass": "#7cb35a", "grass2": "#a9cf62", "dirt": "#9a6644", "rock": "#7d7278", "leaves": "#3f8f52", "trunk": "#6b4630"},
                   "rotate": [0, 20, 0]},
                  {"shape": "rock", "radius": 0.28, "seed": 5, "squash": 0.8, "position": [-2.9, 0.5, -0.6], "material": "stone"},
                  {"shape": "rock", "radius": 0.18, "seed": 9, "squash": 0.8, "position": [2.7, -0.9, 0.4], "material": "stone"},
                  {"shape": "rock", "radius": 0.12, "seed": 2, "squash": 0.8, "position": [-2.3, -1.6, 0.8], "material": "stone"},
              ],
              spp=48, preview_spp=10, bounces=5),
            L("clouds", y0=0.78, y1=1.05, coverage=0.4, softness=0.12, scale=0.5, stretch=2.2, color="@highlight", shade="mix(@horizon,@sky_mid,0.6)",
              light_x=0.8, light_y=0.2, density=0.9, edge_glow=0.1, seed=7),
        ],
        post=dict(vignette=0.2, grain=0.01, bloom=0.12, bloom_threshold=0.75),
    )


def box(pos, size, mat, rot=0):
    return {"shape": "box", "size": size, "position": pos, "rotate": [0, rot, 0], "material": mat}


@preset("iso-room")
def _():
    objs = [
        box([0, -0.1, 0], [4.2, 0.2, 4.2], "floor"),
        box([-2.0, 1.4, 0], [0.2, 3.0, 4.2], "wall"),
        box([0, 1.4, -2.0], [4.2, 3.0, 0.2], "wall2"),
        # window (emissive pane) on back wall
        box([0.6, 1.75, -1.89], [1.3, 1.1, 0.04], "window"),
        box([0.6, 1.17, -1.82], [1.5, 0.06, 0.18], "trim"),
        box([0.6, 2.33, -1.86], [1.5, 0.06, 0.1], "trim"),
        box([0.6, 1.75, -1.86], [0.05, 1.1, 0.08], "trim"),
        # rug
        box([0.3, 0.015, 0.4], [2.2, 0.03, 1.6], "rug"),
        # bed against left wall
        box([-1.25, 0.2, 0.9], [1.3, 0.4, 2.0], "wood"),
        box([-1.25, 0.47, 0.95], [1.22, 0.16, 1.9], "sheet"),
        box([-1.25, 0.6, 0.3], [1.0, 0.12, 0.42], "pillow"),
        box([-1.25, 0.58, 1.3], [1.24, 0.1, 1.0], "blanket"),
        box([-1.86, 0.75, 0.9], [0.1, 0.9, 2.0], "wood"),
        # desk under window
        box([0.75, 0.78, -1.55], [1.5, 0.06, 0.65], "wood"),
        box([0.08, 0.39, -1.55], [0.06, 0.78, 0.6], "wood"),
        box([1.42, 0.39, -1.55], [0.06, 0.78, 0.6], "wood"),
        box([0.55, 1.03, -1.65], [0.55, 0.36, 0.04], "screen"),
        box([0.55, 0.83, -1.6], [0.08, 0.06, 0.08], "dark"),
        # chair
        box([0.8, 0.45, -0.95], [0.5, 0.06, 0.5], "accent"),
        box([0.8, 0.75, -0.72], [0.5, 0.6, 0.06], "accent"),
        box([0.8, 0.22, -0.95], [0.06, 0.44, 0.06], "dark"),
        # shelf with books on left wall
        box([-1.82, 1.85, -1.0], [0.32, 0.05, 1.2], "wood"),
        # plant
        {"shape": "cylinder", "radius": 0.2, "height": 0.4, "position": [1.55, 0.2, 1.4], "material": "pot"},
        {"shape": "sphere", "radius": 0.32, "position": [1.55, 0.68, 1.4], "material": "leaf"},
        {"shape": "sphere", "radius": 0.22, "position": [1.4, 0.95, 1.3], "material": "leaf"},
        {"shape": "sphere", "radius": 0.2, "position": [1.7, 0.9, 1.5], "material": "leaf"},
        # lamp on desk
        {"shape": "cylinder", "radius": 0.08, "height": 0.04, "position": [1.2, 0.83, -1.7], "material": "dark"},
        {"shape": "cylinder", "radius": 0.015, "height": 0.35, "position": [1.2, 1.0, -1.7], "material": "dark"},
        {"shape": "sphere", "radius": 0.09, "position": [1.2, 1.2, -1.7], "material": "bulb"},
        # painting on left wall
        box([-1.89, 1.6, 0.9], [0.04, 0.7, 1.0], "frame"),
        box([-1.86, 1.6, 0.9], [0.02, 0.58, 0.88], "art"),
    ]
    book_cols = ["book1", "book2", "book3", "book1", "book2"]
    for i, c in enumerate(book_cols):
        h = 0.26 + 0.06 * ((i * 7) % 3)
        objs.append(box([-1.82, 1.875 + h / 2, -1.45 + i * 0.13], [0.22, h, 0.1], c))
    return dict(
        description="Isometric cosy bedroom diorama with soft window light (path traced)",
        tags=["3d", "isometric", "room", "cozy", "diorama", "interior", "game"],
        palette="sakura-pastel", palettes=["sakura-pastel", "arctic-glass", "desert-gold", "forest-mist", "retro-game"],
        size="desktop", seed=6,
        layers=[
            L("sky", stops=[[0, "@sky_mid"], [1, "@sky_top"]]),
            L("glow", x=0.5, y=0.55, radius=0.5, color="@highlight", strength=0.25),
            L("render3d", transparent=True,
              camera={"kind": "ortho", "position": [9, 7.6, 9], "target": [0, 0.95, 0], "ortho_height": 6.2},
              sky={"kind": "gradient", "zenith": "@highlight", "horizon": "@sky_mid", "ground": "@sky_mid", "intensity": 0.75,
                   "sun_color": "@sun", "sun_intensity": 2.4, "sun_elevation": 40, "sun_azimuth": 160, "sun_size": 4},
              materials={
                  "floor": {"kind": "diffuse", "color": "#d8b48c"},
                  "wall": {"kind": "diffuse", "color": "@horizon"},
                  "wall2": {"kind": "diffuse", "color": "mix(@horizon,@far,0.25)"},
                  "window": {"kind": "emissive", "color": "#fff3dc", "emission": 1.6},
                  "trim": {"kind": "diffuse", "color": "#ffffff"},
                  "rug": {"kind": "diffuse", "color": "@accent2"},
                  "wood": {"kind": "diffuse", "color": "#b07a52"},
                  "sheet": {"kind": "diffuse", "color": "#ffffff"},
                  "pillow": {"kind": "diffuse", "color": "@glow"},
                  "blanket": {"kind": "diffuse", "color": "@mid"},
                  "screen": {"kind": "emissive", "color": "@accent2", "emission": 0.9},
                  "dark": {"kind": "plastic", "color": "#3a3442", "roughness": 0.4},
                  "accent": {"kind": "plastic", "color": "@accent", "roughness": 0.5},
                  "pot": {"kind": "plastic", "color": "#e9e2d8", "roughness": 0.3},
                  "leaf": {"kind": "diffuse", "color": "#6fa36a"},
                  "bulb": {"kind": "emissive", "color": "#ffd9a0", "emission": 4.0},
                  "frame": {"kind": "diffuse", "color": "#ffffff"},
                  "art": {"kind": "diffuse", "color": "@accent"},
                  "book1": {"kind": "diffuse", "color": "@near"},
                  "book2": {"kind": "diffuse", "color": "@accent2"},
                  "book3": {"kind": "diffuse", "color": "@glow"},
              },
              objects=objs,
              lights=[
                  {"kind": "rect", "position": [0.6, 1.8, -3.2], "target": [0.6, 0.6, 0.5], "size": [1.4, 1.2], "color": "#fff1d6", "intensity": 10},
                  {"kind": "rect", "position": [3.5, 5.0, 3.5], "target": [0, 0, 0], "size": [3, 3], "color": "#ffffff", "intensity": 1.2},
              ],
              spp=64, preview_spp=12, bounces=5),
        ],
        post=dict(vignette=0.12, grain=0.008, tonemap="none"),
    )


# --------------------------------------------------------------------------- game assets

@preset("parallax-forest")
def _():
    return dict(
        description="Game parallax background: 4 seamless layers (sky, far hills, mid forest, near forest)",
        tags=["game", "parallax", "background", "forest", "seamless", "2d"],
        palette="retro-game", palettes=["retro-game", "forest-mist", "golden-hour", "ember-dusk", "sakura-pastel"],
        size="fhd", seed=10,
        layers=[
            L("sky", id="sky", stops=[[0, "@sky_top"], [0.7, "@sky_mid"], [1, "@horizon"]]),
            L("sun", id="sky2", x=0.75, y=0.25, radius=0.06, color="@sun", glow=4, glow_strength=0.35),
            L("ridge", id="far", style="hills", tile=True, y=0.62, amplitude=0.2, scale=0.5, color="@far", color_bottom="mix(@far,@mid,0.5)", light=0.25, haze=0.15, seed=1),
            L("forest", id="mid", style="round", tile=True, y=0.74, height=0.12, density=16, color="@mid", undulation=0.02, seed=2),
            L("forest", id="near", style="pine", tile=True, y=0.88, height=0.22, density=9, color="@near", undulation=0.02, seed=3),
        ],
        outputs=[
            {"name": "1_sky", "layers": ["sky", "sky2"]},
            {"name": "2_far", "layers": ["far"], "transparent": True},
            {"name": "3_mid", "layers": ["mid"], "transparent": True},
            {"name": "4_near", "layers": ["near"], "transparent": True},
        ],
        post=dict(vignette=0.0, grain=0.0),
    )


@preset("tileset")
def _():
    return dict(
        description="Seamless 256px game tiles: grass, stone, water, sand, dirt, brick, wood, lava",
        tags=["game", "tiles", "tileset", "seamless", "texture", "2d"],
        palette="retro-game", palettes=["retro-game"],
        size=[1024, 512], seed=4,
        layers=[L("tileset", tile=256, columns=4, kinds=["grass", "stone", "water", "sand", "dirt", "brick", "wood", "lava"])],
        outputs=[{"name": k, "layers": ["tiles"], "crop": [(i % 4) / 4, (i // 4) / 2, 0.25, 0.5]}
                 for i, k in enumerate(["grass", "stone", "water", "sand", "dirt", "brick", "wood", "lava"])],
        post=dict(vignette=0.0, grain=0.0, tonemap="none"),
    ) | {"layers": [L("tileset", id="tiles", tile=256, columns=4, kinds=["grass", "stone", "water", "sand", "dirt", "brick", "wood", "lava"])]}


def rotp(pts, ang, cx, cy):
    a = math.radians(ang)
    return [[round(cx + (x - cx) * math.cos(a) - (y - cy) * math.sin(a), 2), round(cy + (x - cx) * math.sin(a) + (y - cy) * math.cos(a), 2)] for x, y in pts]


def lin(x0, y0, x1, y1, *stops):
    return {"linear": {"from": [x0, y0], "to": [x1, y1], "stops": [[t, c] for t, c in stops]}}


def rad(cx, cy, r, *stops):
    return {"radial": {"center": [cx, cy], "radius": r, "stops": [[t, c] for t, c in stops]}}


OUTLINE = {"color": "#1d1a2b", "width": 12}


def icon_gem(ox):
    def P(pts):
        return [[ox + x, y] for x, y in pts]
    out = P([(176, 150), (336, 150), (400, 222), (256, 412), (112, 222)])
    return [
        {"shape": "ellipse", "cx": ox + 256, "cy": 440, "rx": 120, "ry": 22, "fill": "#000000", "opacity": 0.22, "blur": 10},
        {"shape": "polygon", "points": out, "fill": "#7a1f45"},
        {"shape": "polygon", "points": P([(206, 150), (306, 150), (330, 222), (182, 222)]), "fill": lin(ox + 256, 150, ox + 256, 222, (0, "#ff9ec0"), (1, "#f0507f"))},
        {"shape": "polygon", "points": P([(176, 150), (206, 150), (182, 222), (112, 222)]), "fill": "#e8457a"},
        {"shape": "polygon", "points": P([(306, 150), (336, 150), (400, 222), (330, 222)]), "fill": "#c12f62"},
        {"shape": "polygon", "points": P([(112, 222), (182, 222), (256, 412)]), "fill": "#d43a6e"},
        {"shape": "polygon", "points": P([(182, 222), (330, 222), (256, 412)]), "fill": lin(ox + 256, 222, ox + 256, 412, (0, "#ff6f9b"), (1, "#a8234f"))},
        {"shape": "polygon", "points": P([(330, 222), (400, 222), (256, 412)]), "fill": "#8f1f48"},
        {"shape": "polygon", "points": out, "stroke": OUTLINE},
        {"shape": "polygon", "points": P([(222, 162), (262, 162), (246, 200), (214, 200)]), "fill": "#ffffff", "opacity": 0.75},
        {"shape": "polygon", "points": P([(352, 112), (360, 132), (380, 140), (360, 148), (352, 168), (344, 148), (324, 140), (344, 132)]), "fill": "#ffffff"},
    ]


def circle_pts(cx, cy, r, a0, a1, n=64):
    return [[round(cx + r * math.cos(math.radians(a0 + (a1 - a0) * i / n)), 2), round(cy + r * math.sin(math.radians(a0 + (a1 - a0) * i / n)), 2)] for i in range(n + 1)]


def icon_potion(ox):
    cx = ox + 256
    liquid = circle_pts(cx, 318, 104, 15, 165)
    return [
        {"shape": "ellipse", "cx": cx, "cy": 440, "rx": 110, "ry": 20, "fill": "#000000", "opacity": 0.22, "blur": 10},
        {"shape": "rect", "x": cx - 34, "y": 150, "w": 68, "h": 90, "radius": 10, "fill": "#cfe9f5", "stroke": OUTLINE},
        {"shape": "circle", "cx": cx, "cy": 318, "r": 112, "fill": rad(cx - 30, 280, 160, (0, "#e9f7ff"), (1, "#9ccbe0")), "stroke": OUTLINE},
        {"shape": "polygon", "points": liquid, "fill": rad(cx - 20, 330, 120, (0, "#b8ff8a"), (1, "#2fae4f"))},
        {"shape": "rect", "x": cx - 70, "y": 335, "w": 140, "h": 10, "radius": 5, "fill": "#e6ffd0", "opacity": 0.7},
        {"shape": "rect", "x": cx - 44, "y": 112, "w": 88, "h": 52, "radius": 12, "fill": lin(cx, 112, cx, 164, (0, "#c48a5a"), (1, "#8a5a36")), "stroke": OUTLINE},
        {"shape": "ellipse", "cx": cx - 52, "cy": 268, "rx": 18, "ry": 36, "rotate": 30, "fill": "#ffffff", "opacity": 0.85},
        {"shape": "circle", "cx": cx + 28, "cy": 380, "r": 10, "fill": "#e6ffd0", "opacity": 0.8},
        {"shape": "circle", "cx": cx - 10, "cy": 400, "r": 6, "fill": "#e6ffd0", "opacity": 0.7},
    ]


def icon_coin(ox):
    cx = ox + 256
    star = []
    for i in range(10):
        r = 62 if i % 2 == 0 else 26
        a = math.radians(-90 + i * 36)
        star.append([round(cx + r * math.cos(a), 2), round(272 + r * math.sin(a), 2)])
    return [
        {"shape": "ellipse", "cx": cx, "cy": 440, "rx": 120, "ry": 22, "fill": "#000000", "opacity": 0.22, "blur": 10},
        {"shape": "circle", "cx": cx, "cy": 282, "r": 150, "fill": "#b9781c", "stroke": OUTLINE},
        {"shape": "circle", "cx": cx, "cy": 266, "r": 150, "fill": rad(cx - 50, 210, 220, (0, "#fff1a8"), (0.5, "#ffc93c"), (1, "#e09a20")), "stroke": OUTLINE},
        {"shape": "ring", "cx": cx, "cy": 266, "r": 112, "width": 10, "fill": "#d8901d"},
        {"shape": "polygon", "points": [[x, y + 6] for x, y in star], "fill": "#c47f18"},
        {"shape": "polygon", "points": star, "fill": lin(cx, 210, cx, 334, (0, "#fff6c8"), (1, "#ffcf4a"))},
        {"shape": "arc", "cx": cx, "cy": 266, "r": 132, "start": 200, "end": 250, "stroke": {"color": "#ffffff", "width": 12}},
    ]


def icon_sword(ox):
    cx, cy = ox + 256, 256
    blade = rotp([(cx - 26, 300), (cx - 26, 90), (cx, 50), (cx + 26, 90), (cx + 26, 300)], 45, cx, cy)
    edge = rotp([(cx, 300), (cx, 56), (cx + 26, 90), (cx + 26, 300)], 45, cx, cy)
    fuller = rotp([(cx - 4, 280), (cx - 4, 110), (cx + 4, 110), (cx + 4, 280)], 45, cx, cy)
    guard = rotp([(cx - 80, 300), (cx + 80, 300), (cx + 80, 332), (cx - 80, 332)], 45, cx, cy)
    grip = rotp([(cx - 16, 332), (cx + 16, 332), (cx + 16, 420), (cx - 16, 420)], 45, cx, cy)
    pc = rotp([(cx, 436)], 45, cx, cy)[0]
    return [
        {"shape": "ellipse", "cx": cx, "cy": 448, "rx": 140, "ry": 18, "fill": "#000000", "opacity": 0.2, "blur": 10},
        {"shape": "polygon", "points": blade, "fill": lin(cx - 120, 120, cx + 60, 330, (0, "#ffffff"), (1, "#a9b6c8")), "stroke": OUTLINE},
        {"shape": "polygon", "points": edge, "fill": "#8796ad", "opacity": 0.55},
        {"shape": "polygon", "points": fuller, "fill": "#6d7b93", "opacity": 0.7},
        {"shape": "polygon", "points": grip, "fill": lin(*grip[0], *grip[2], (0, "#7a4a2e"), (1, "#4d2d1b")), "stroke": OUTLINE},
        {"shape": "polygon", "points": guard, "fill": lin(*guard[0], *guard[2], (0, "#ffe07a"), (1, "#d18d1d")), "stroke": OUTLINE},
        {"shape": "circle", "cx": pc[0], "cy": pc[1], "r": 26, "fill": rad(pc[0] - 8, pc[1] - 8, 30, (0, "#ffe9a0"), (1, "#d18d1d")), "stroke": OUTLINE},
        {"shape": "circle", "cx": rotp([(cx, 316)], 45, cx, cy)[0][0], "cy": rotp([(cx, 316)], 45, cx, cy)[0][1], "r": 12, "fill": "#e8457a"},
    ]


def icon_chest(ox):
    cx = ox + 256
    x0, x1 = cx - 160, cx + 160
    lid = f"M {x0} 236 L {x0} 196 C {x0} 120 {x1} 120 {x1} 196 L {x1} 236 Z"
    return [
        {"shape": "ellipse", "cx": cx, "cy": 440, "rx": 175, "ry": 22, "fill": "#000000", "opacity": 0.24, "blur": 10},
        {"shape": "rect", "x": x0, "y": 230, "w": 320, "h": 180, "radius": 14, "fill": lin(cx, 230, cx, 410, (0, "#a8673a"), (1, "#6e3e22")), "stroke": OUTLINE},
        {"shape": "path", "d": lid, "fill": lin(cx, 130, cx, 236, (0, "#c27c47"), (1, "#8a5130")), "stroke": OUTLINE},
        {"shape": "rect", "x": x0, "y": 226, "w": 320, "h": 26, "fill": lin(cx, 226, cx, 252, (0, "#ffe07a"), (1, "#c98a1c")), "stroke": {"color": "#1d1a2b", "width": 8}},
        {"shape": "rect", "x": x0 + 40, "y": 140, "w": 30, "h": 270, "fill": "#e2a93a", "opacity": 0.95},
        {"shape": "rect", "x": x1 - 70, "y": 140, "w": 30, "h": 270, "fill": "#e2a93a", "opacity": 0.95},
        {"shape": "rect", "x": cx - 32, "y": 222, "w": 64, "h": 78, "radius": 10, "fill": lin(cx, 222, cx, 300, (0, "#fff1a8"), (1, "#d8961f")), "stroke": OUTLINE},
        {"shape": "circle", "cx": cx, "cy": 254, "r": 10, "fill": "#1d1a2b"},
        {"shape": "rect", "x": cx - 4, "y": 256, "w": 8, "h": 24, "fill": "#1d1a2b"},
        {"shape": "rect", "x": x0 + 16, "y": 270, "w": 288, "h": 6, "radius": 3, "fill": "#ffffff", "opacity": 0.12},
    ]


@preset("rpg-icons")
def _():
    makers = [("gem", icon_gem), ("potion", icon_potion), ("coin", icon_coin), ("sword", icon_sword), ("chest", icon_chest)]
    layers, outputs = [], []
    for i, (n, fn) in enumerate(makers):
        layers.append(L("shapes", id=n, viewbox=[2560, 512], fit="contain", items=fn(i * 512)))
        outputs.append({"name": n, "layers": [n], "transparent": True, "crop": [i / 5, 0, 0.2, 1]})
    return dict(
        description="Polished RPG item icons on transparency: gem, potion, coin, sword, chest",
        tags=["game", "icons", "items", "rpg", "ui", "transparent", "2d"],
        palette="retro-game", palettes=["retro-game"], size=[2560, 512], seed=1, transparent=True,
        layers=layers, outputs=outputs, post=dict(vignette=0.0, grain=0.0, tonemap="none"),
    )


def button(x, y, w, h, top, bot, label_w):
    return [
        {"shape": "rect", "x": x, "y": y + 10, "w": w, "h": h, "radius": h / 2, "fill": "#000000", "opacity": 0.25, "blur": 6},
        {"shape": "rect", "x": x, "y": y + 6, "w": w, "h": h, "radius": h / 2, "fill": "shade(" + bot + ",0.6)"},
        {"shape": "rect", "x": x, "y": y, "w": w, "h": h, "radius": h / 2, "fill": lin(x, y, x, y + h, (0, top), (1, bot))},
        {"shape": "rect", "x": x + 14, "y": y + 8, "w": w - 28, "h": h * 0.36, "radius": h * 0.18, "fill": "#ffffff", "opacity": 0.28},
        {"shape": "rect", "x": x + (w - label_w) / 2, "y": y + h / 2 - 7, "w": label_w, "h": 14, "radius": 7, "fill": "#ffffff", "opacity": 0.9},
    ]


@preset("ui-kit")
def _():
    items = [
        # panel
        {"shape": "rect", "x": 120, "y": 120, "w": 760, "h": 760, "radius": 36, "fill": "#000000", "opacity": 0.3, "blur": 18},
        {"shape": "rect", "x": 120, "y": 100, "w": 760, "h": 760, "radius": 36, "fill": lin(0, 100, 0, 860, (0, "#2c3350"), (1, "#1b2036")), "stroke": {"color": "#4b5680", "width": 4}},
        {"shape": "rect", "x": 120, "y": 100, "w": 760, "h": 110, "radius": 36, "fill": lin(0, 100, 0, 210, (0, "@accent"), (1, "shade(@accent,0.75)"))},
        {"shape": "rect", "x": 120, "y": 170, "w": 760, "h": 40, "fill": "shade(@accent,0.75)"},
        {"shape": "rect", "x": 330, "y": 145, "w": 340, "h": 20, "radius": 10, "fill": "#ffffff", "opacity": 0.9},
        # health / mana bars
        {"shape": "rect", "x": 190, "y": 270, "w": 620, "h": 44, "radius": 22, "fill": "#11152a"},
        {"shape": "rect", "x": 196, "y": 276, "w": 430, "h": 32, "radius": 16, "fill": lin(0, 276, 0, 308, (0, "#ff7a8a"), (1, "@accent2"))},
        {"shape": "rect", "x": 206, "y": 280, "w": 410, "h": 9, "radius": 5, "fill": "#ffffff", "opacity": 0.35},
        {"shape": "rect", "x": 190, "y": 340, "w": 620, "h": 44, "radius": 22, "fill": "#11152a"},
        {"shape": "rect", "x": 196, "y": 346, "w": 300, "h": 32, "radius": 16, "fill": lin(0, 346, 0, 378, (0, "#8fd3ff"), (1, "@water"))},
        {"shape": "rect", "x": 206, "y": 350, "w": 280, "h": 9, "radius": 5, "fill": "#ffffff", "opacity": 0.35},
        # slider
        {"shape": "rect", "x": 190, "y": 452, "w": 620, "h": 12, "radius": 6, "fill": "#11152a"},
        {"shape": "rect", "x": 190, "y": 452, "w": 360, "h": 12, "radius": 6, "fill": "@accent"},
        {"shape": "circle", "cx": 550, "cy": 458, "r": 26, "fill": rad(542, 450, 30, (0, "#ffffff"), (1, "#d9deef")), "stroke": {"color": "shade(@accent,0.75)", "width": 5}},
        # toggles
        {"shape": "rect", "x": 190, "y": 520, "w": 120, "h": 60, "radius": 30, "fill": "@mid"},
        {"shape": "circle", "cx": 280, "cy": 550, "r": 24, "fill": "#ffffff"},
        {"shape": "rect", "x": 350, "y": 520, "w": 120, "h": 60, "radius": 30, "fill": "#3a4266"},
        {"shape": "circle", "cx": 380, "cy": 550, "r": 24, "fill": "#c9cfe6"},
        # inventory slots
    ]
    for i in range(5):
        x = 190 + i * 126
        items += [
            {"shape": "rect", "x": x, "y": 640, "w": 106, "h": 106, "radius": 18, "fill": "#151a30", "stroke": {"color": "#4b5680", "width": 4}},
            {"shape": "rect", "x": x + 8, "y": 648, "w": 90, "h": 30, "radius": 12, "fill": "#ffffff", "opacity": 0.05},
        ]
    items += [{"shape": "circle", "cx": 243, "cy": 693, "r": 26, "fill": rad(235, 685, 30, (0, "#fff1a8"), (1, "#e09a20"))},
               {"shape": "polygon", "points": [[369, 663], [399, 693], [369, 723], [339, 693]], "fill": lin(339, 663, 399, 723, (0, "#ff9ec0"), (1, "#c12f62"))}]
    # buttons column
    items += button(1000, 140, 440, 96, "mix(@accent,#ffffff,0.25)", "@accent", 150)
    items += button(1000, 290, 440, 96, "mix(@mid,#ffffff,0.25)", "@mid", 190)
    items += button(1000, 440, 440, 96, "mix(@accent2,#ffffff,0.25)", "@accent2", 120)
    items += button(1000, 590, 440, 96, "#7d86a8", "#4f5878", 170)
    # round icon buttons
    for i, c in enumerate(["@accent", "@mid", "@accent2"]):
        x = 1040 + i * 150
        items += [
            {"shape": "circle", "cx": x + 50, "cy": 806, "r": 50, "fill": "shade(" + c + ",0.6)"},
            {"shape": "circle", "cx": x + 50, "cy": 800, "r": 50, "fill": lin(0, 750, 0, 850, (0, "mix(" + c + ",#ffffff,0.25)"), (1, c))},
            {"shape": "ellipse", "cx": x + 50, "cy": 774, "rx": 32, "ry": 14, "fill": "#ffffff", "opacity": 0.3},
        ]
    items += [{"shape": "polygon", "points": [[1078, 780], [1078, 820], [1112, 800]], "fill": "#ffffff"},
              {"shape": "rect", "x": 1225, "y": 778, "w": 14, "h": 44, "radius": 4, "fill": "#ffffff"},
              {"shape": "rect", "x": 1246, "y": 778, "w": 14, "h": 44, "radius": 4, "fill": "#ffffff"},
              {"shape": "line", "points": [[1370, 785], [1400, 815]], "stroke": {"color": "#ffffff", "width": 12}},
              {"shape": "line", "points": [[1400, 785], [1370, 815]], "stroke": {"color": "#ffffff", "width": 12}}]
    return dict(
        description="Game UI kit on transparency: panel, bars, slider, toggles, slots and buttons",
        tags=["game", "ui", "buttons", "hud", "interface", "transparent", "2d"],
        palette="retro-game", palettes=["retro-game", "neon-synth", "midnight-teal", "sakura-pastel"],
        size=[1600, 1000], seed=1, transparent=True,
        layers=[L("shapes", viewbox=[1600, 1000], fit="contain", items=items)],
        post=dict(vignette=0.0, grain=0.0, tonemap="none"),
    )


def main():
    os.makedirs(OUT, exist_ok=True)
    for f in os.listdir(OUT):
        if f.endswith(".json"):
            os.remove(os.path.join(OUT, f))
    for name, fn in PRESETS.items():
        d = {"lumen": 1, "name": name}
        d.update(fn())
        with open(os.path.join(OUT, name + ".json"), "w") as fh:
            json.dump(d, fh, indent=1)
            fh.write("\n")
    print(f"wrote {len(PRESETS)} presets to {OUT}")


if __name__ == "__main__":
    main()
