---
name: lumen-art
description: Create meaningful, clean, high-end wallpapers (2D illustration and path-traced 3D) and pro-quality 2D game art (lit parallax environments, autotile terrain, seamless top-down tiles, item icons, 9-slice UI kits, all exported as PNG + atlas + JSON) with the Lumen engine. Use whenever a user asks for a wallpaper, background, desktop/phone art, a scenic or abstract image made with code, or game assets. Works for any AI with a code sandbox: prebuilt binary → build from source → pure-Python fallback → hand-written code.
version: 0.2.0
author: AmPa Studio
license: MIT
---

# Lumen Art Skill

> **خلاصهٔ فارسی:** این مهارت به هر هوش مصنوعیِ دارای سندباکس کمک می‌کند والپیپرهای دوبعدی و سه‌بعدیِ تمیز، معنادار و باکیفیت و همچنین دارایی‌های بازی دوبعدی (تایل، آیکون، پس‌زمینهٔ پارالاکس، رابط کاربری) بسازد. ترتیب کار: (۱) باینری آمادهٔ `lumen` را از Releases بگیر، (۲) اگر نشد با `cargo build --release` بساز، (۳) اگر Rust در دسترس نبود از رندرر پایتونی `lumen_py` (فقط numpy و Pillow) استفاده کن، (۴) و اگر هیچ‌کدام نشد طبق بخش «کد خودت را بنویس» همین تکنیک‌ها را پیاده کن. همیشه از یک پریست شروع کن، فقط پارامترهای امن (پالت، seed، اندازه، حال‌وهوا) را تغییر بده، با `lumen check` اعتبارسنجی کن، تصویر را با `lumen inspect` و چشم خودت بررسی کن و بعد ارسال کن. هرگز تصویر شلوغ، نویز تصادفی، خط‌خطی، یا تصویر خالی تحویل نده. برای دارایی‌های بازی (بخش 5b) از پریست‌های parallax-forest، parallax-crystal-cave، platformer-tileset، tileset، rpg-icons و ui-kit استفاده کن؛ هر کدام PNG جداگانه، اطلس و فایل JSON می‌دهند و با `lumen inspect out.json` بررسی می‌شوند.

Lumen renders **declarative JSON scenes**. You describe *what* is in the picture (a sky, a sun, a mountain range, a lake, a 3D still life); the engine handles composition, anti-aliasing, colour harmony, tone mapping and dithering. This is why small models get clean results: pick a preset, change a few safe knobs, render, check.

---

## 1. When to use

Use this skill for: wallpapers (phone, desktop, 4K, ultrawide), scenic or abstract art made with code, posters/backgrounds, 3D renders of simple objects, and 2D game assets (tilesets, item icons, parallax layers, UI buttons/panels).

Do **not** use it for: photos of real people, logos with exact brand marks, or images that need readable text (Lumen deliberately renders no text; add text in another tool only if the user explicitly asks).

---

## 2. Getting a renderer (fallback chain)

Work down this list and stop at the first step that works. Total time budget for setup: ~3 minutes.

### Step 1 — prebuilt binary (fastest)

```bash
REPO=amirmahdipa77-tech/lumen-art-engine
OS=$(uname -s); ARCH=$(uname -m)
case "$OS-$ARCH" in
  Linux-x86_64)   T=x86_64-unknown-linux-musl ;;
  Linux-aarch64|Linux-arm64) T=aarch64-unknown-linux-musl ;;
  Darwin-arm64)   T=aarch64-apple-darwin ;;
  Darwin-x86_64)  T=x86_64-apple-darwin ;;
  *)              T=x86_64-pc-windows-msvc ;;   # Windows: file ends in .exe
esac
curl -fsSL -o lumen "https://github.com/$REPO/releases/latest/download/lumen-$T" && chmod +x lumen && ./lumen --version
```

Linux binaries are static (musl), so they run in any container. If the repository is private, the download needs a token: `gh release download --repo $REPO --pattern "lumen-$T"` or `curl -H "Authorization: Bearer $GITHUB_TOKEN" -H "Accept: application/octet-stream" <asset API url>`. If that is not possible, go to step 2.

### Step 2 — build from source (needs Rust, ~1–2 min)

```bash
git clone https://github.com/amirmahdipa77-tech/lumen-art-engine && cd lumen-art-engine
command -v cargo || (curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --no-modify-path && . "$HOME/.cargo/env")
cargo build --release && cp target/release/lumen ./lumen
```

If `cargo build` fails with `linker 'cc' not found`, there is no C linker in the sandbox. Install one (`apt-get install -y gcc`), or use zig as the linker: `pip install ziglang`, then create an executable `cc` script on PATH that runs `python3 -m ziglang cc "$@"` (drop the `--target=` flag and `-Wl,--fix-cortex-a53-843419`, which zig does not accept). If that is still blocked, go to step 3.

### Step 3 — pure-Python fallback (numpy + Pillow only)

```bash
pip install numpy pillow
cd lumen-art-engine/python
python -m lumen_py preset list
python -m lumen_py preset render mountain-lake-sunset --size desktop -o out.png
python -m lumen_py render ../examples/minimal-sunset.json -o out.png
```

`lumen_py` reads the **same** scene files and presets. All 2D layers are implemented and look nearly identical to the Rust output. Game art: `icons` (`rpg-icons`), `ui_kit` (`ui-kit`) and `topdown_tiles` (`tileset`) are implemented with the same lighting and export the same PNGs + JSON; `scenery`, `light_shafts` and `terrain_tiles` (`parallax-forest`, `parallax-crystal-cave`, `platformer-tileset`) need the Rust binary — `lumen_py` stops with a clear message for those. 3D (`render3d`) uses a simpler SDF ray-marcher (direct light, soft shadows, AO, one reflection/refraction bounce) at reduced internal resolution: fine for a preview, not as rich as the Rust path tracer. Run it from the repo so it finds `palettes/` and `presets/`.

### Step 4 — nothing runs? Write the code yourself

Follow section 8. Use the same design rules; never fall back to random shapes.

---

## 3. Core commands

| Command | What it does |
|---|---|
| `lumen preset list` | all presets with descriptions and recommended palettes (`--json` for machine use) |
| `lumen preset render NAME -o out.png --size phone` | render a preset |
| `lumen preset show NAME > my.json` | dump a preset's JSON so you can customise it |
| `lumen render scene.json -o out.png [--size S] [--seed N] [--palette P] [--spp N] [--preview]` | render a scene file |
| `lumen check scene.json` | validate; prints exact errors (unknown keys, bad colours, bad roles) and warnings (clutter, missing background) |
| `lumen inspect out.png` | quality report: contrast, exposure, clipping, busy-ness; verdict `ok` / `review` |
| `lumen palette list` / `lumen palette show NAME` | curated palettes and their 15 colour roles |
| `lumen schema` | JSON Schema of the scene format (generated from the engine, always current) |
| `lumen sizes` | named sizes |

Sizes: `phone` 1179×2556, `phone-hd` 1290×2796, `android` 1440×3120, `tablet` 2048×2732, `fhd` 1920×1080, `desktop` 2560×1440, `4k` 3840×2160, `ultrawide` 3440×1440, `square` 2048×2048, `preview` 960×540, `preview-phone` 590×1278, or any `WxH`.

Speed guide (2 CPU cores): 2D presets render 4K in a few seconds. 3D presets at 1920×1080: 15–60 s. Use `--preview` (or `--size preview`) to iterate, then render the final size once. Lower `--spp` if time is tight (48 is fine, denoiser cleans the rest).

Multi-output presets (parallax, tiles, icons) also write `out_<name>.png` files next to `out.png`.

---

## 4. Choosing a preset from the request

Map the user's words to a preset, then to a palette from the preset's recommended list. Default size: phone if they say phone/mobile/iPhone/Android, otherwise `desktop` (or `4k` if they ask for 4K/ultra HD).

| User says… | Preset | Good palettes | Notes |
|---|---|---|---|
| sunset, mountains, lake, calm, low-poly, landscape | `mountain-lake-sunset` | ember-dusk, golden-hour, ocean-dusk, sakura-pastel | the safest all-rounder |
| night, stars, northern lights, aurora, snow, Nordic, cold | `aurora-peaks` | polar-aurora, midnight-teal, deep-cosmos | |
| space, planet, galaxy, nebula, sci-fi, Saturn | `ringed-planet` | deep-cosmos, midnight-teal, lava-noir, neon-synth | |
| retro, 80s, neon, synthwave, outrun, vaporwave, cyber | `synthwave-horizon` | neon-synth, lava-noir, midnight-teal | |
| desert, dunes, minimal, warm, paper-cut, sand | `paper-dunes` | desert-gold, sakura-pastel, golden-hour, monochrome-ink | |
| ocean, sea, beach, waves, dusk, sailing mood | `ocean-dusk` | ocean-dusk, ember-dusk, golden-hour | |
| forest, fog, mist, morning, nature, green, calm | `misty-forest` | forest-mist, monochrome-ink, alpine-morning | |
| abstract, geometric, Bauhaus, poster, modern art, shapes | `bauhaus-sun` | bauhaus-classic, monochrome-ink, desert-gold | |
| 3D, glass, chrome, luxury, product-style, abstract render | `glass-sculpture` | sakura-pastel, arctic-glass, desert-gold, midnight-teal | 3D, ~60 s at FHD |
| fantasy, floating island, game world, whimsical, low-poly 3D | `floating-island` | golden-hour, alpine-morning, sakura-pastel, retro-game | 3D |
| cozy room, isometric, interior, diorama, bedroom | `iso-room` | sakura-pastel, arctic-glass, forest-mist | 3D |
| game background, side-scroller, parallax, forest level, day | `parallax-forest` | (colours are in the preset) | 6 seamless layers + light-shaft overlay + JSON; see 5b |
| cave, dungeon, night, dark level, crystals, glowing, underground | `parallax-crystal-cave` | (in preset) | 6 seamless layers, emissive crystals that light the rock |
| platformer tiles, terrain, ground tiles, autotile, 9-slice, Mario-like | `platformer-tileset` | (in preset) | 21 autotiles + 10 decorations + level preview + JSON |
| tiles, tileset, top-down, RPG map, textures, seamless | `tileset` | (in preset) | 8 materials × 3 variants, 128 px, seamless + preview |
| item icons, RPG items, inventory, loot, pickups | `rpg-icons` | (in preset) | 12 transparent icons + sheet + JSON |
| game UI, buttons, HUD, health bar, menu, panel, inventory slots | `ui-kit` | (in preset; recolour via layer fields) | 9-slice panels, buttons ×3 states, bars, slots… + JSON |

Mood → palette shortcuts: warm/romantic → `ember-dusk`, `golden-hour`; calm/cool → `ocean-dusk`, `midnight-teal`; fresh/day → `alpine-morning`; soft/cute → `sakura-pastel`; dramatic/dark → `lava-noir`; clean/bright → `arctic-glass`; minimal/monochrome → `monochrome-ink`; playful game → `retro-game`.

If nothing matches, pick the closest preset and adapt it (section 5) rather than inventing a new scene from nothing. A wallpaper with one clear subject beats a clever but confused one.

**Safe knobs** (cannot break composition): `--palette`, `--seed` (new variation of the same scene), `--size`, a layer's `opacity`, sun `x`/`y` within the sky, `amplitude` ±30 %, star `count`, clouds `coverage`, `post.exposure` (−0.5…+0.5), `post.saturation` (0.8…1.2), `post.vignette` (0…0.4). Make one or two changes per iteration.

---

## 5. Scene JSON authoring guide

A scene is an object with `layers` painted back-to-front. Positions are fractions of the frame (`x`: 0 left → 1 right, `y`: 0 top → 1 bottom). Radii are fractions of the shorter side. Colours:

- `"@role"` — a palette role (preferred; keeps colours harmonious and palette-swappable). Roles: `sky_top sky_mid horizon sun glow far mid near ground water accent accent2 highlight shadow ink`.
- `"#rrggbb"` — exact colour.
- `"mix(@far,@horizon,0.35)"` — perceptual (OKLab) mix; `"shade(@accent,0.8)"` — darker/brighter.

Top level keys: `name, description, tags, size, seed, palette, palettes, transparent, layers, post, outputs, light`. `outputs` items: `{name, layers:[ids], transparent, crop, parallax}`.

### Layer types

| type | purpose | key fields (defaults in `lumen schema`) |
|---|---|---|
| `fill` | flat background | `color` |
| `sky` | vertical gradient | `stops: [[0,"@sky_top"],[1,"@horizon"]]`, `span: [top,bottom]` |
| `glow` | soft light bloom (additive) | `x y radius color strength squash` |
| `sun` | sun / moon disc with halo | `x y radius color color_bottom glow glow_strength bands band_start style:"disc"/"moon"` |
| `stars` | blue-noise star field (never clumps) | `count y0 y1 size twinkle fade` |
| `ridge` | mountains, hills, dunes | `style: smooth/hills/jagged/lowpoly/dunes`, `y` (base line), `amplitude`, `scale`, `color color_bottom`, `light light_x`, `haze mist`, `snow:{line,amount,color}`, `peak:{x,height,width}` (focal mountain), `rim`, `shadow` (paper look), `tile` (seamless) |
| `water` | lake/sea with real reflection of everything above | `y color color_far reflect ripple streaks waves sun_x glitter darken` |
| `clouds` | soft lit clouds in a band | `y0 y1 coverage softness scale stretch color shade light_x light_y edge_glow` |
| `aurora` | aurora curtains (additive) | `y height color color_top intensity ribbons sway rays` |
| `fog` | mist band or bottom fog | `y height color density wisps from_bottom` |
| `grid` | synthwave perspective floor | `y color floor floor_far spacing width glow` |
| `planet` | shaded planet, bands, atmosphere, rings with shadows | `x y radius colors light atmosphere rings:{inner,outer,tilt,angle,color,color2,opacity}` |
| `nebula` | localised galactic cloud band with dust | `x y angle width length colors intensity dust` |
| `forest` | pine/round tree silhouettes on a hill line | `y height density color style tile` |
| `shapes` | vector graphics (anti-aliased) | `viewbox fit:contain/cover/stretch items shadow glow` |
| `tileset` | legacy flat game tiles (prefer `topdown_tiles`) | `tile columns kinds` |
| `scenery` | lit side-view environment layer (game parallax) | `element: clouds/mountains/treeline/trees/ground/foreground/cave_back/cave_rocks/cave_ground/cave_ceiling/motes`, `y height depth density focus tile blur haze haze_color mist`, colours `foliage foliage_dark trunk rock ground grass accent emissive water_color`, `glow water snow conifers seed` |
| `light_shafts` | volumetric god rays through gaps in what is painted so far | `strength color length threshold beams span tile` |
| `terrain_tiles` | platformer autotile atlas + decorations + level preview | `tile material:grass/snow top soil rock foliage foliage_dark accent decorations preview sky_top sky_bottom` |
| `topdown_tiles` | top-down seamless tiles, 3 variants each | `tile kinds:[grass,dirt,cobble,water,sand,brick,planks,lava] variants preview` |
| `icons` | lit item icons (sheet + PNG each) | `cell columns items:[gem,potion_red,potion_blue,coin,sword,shield,bow,scroll,key,chest,heart,mushroom] outline outline_color shadow rim rim_color` |
| `ui_kit` | 9-slice UI atlas | `panel trim primary secondary health mana stamina scale` |
| `render3d` | path-traced 3D scene | `camera sky materials objects lights spp bounces transparent fog exposure` |

Every layer also accepts `opacity`, `blend` (`normal add screen multiply overlay soft_light`), `id`, `enabled`.

**Shape items** (`shapes.items`): `{"shape":"circle","cx":..,"cy":..,"r":..}`, `ellipse (rx ry rotate)`, `rect (x y w h radius rotate)`, `polygon (points)`, `path (d: SVG M L H V C S Q T Z)`, `line (points)`, `ring (r width)`, `arc (r start end)`. Each has `fill` (colour, `{"linear":{from,to,stops}}` or `{"radial":{center,radius,stops}}`), optional `stroke:{color,width}`, `opacity`, `blend`, `blur`. Coordinates are in `viewbox` units.

**3D objects** (`render3d.objects`): `sphere(radius)`, `plane`, `disk(radius)`, `box(size)`, `round_box(size,radius)`, `cylinder(radius,height)`, `torus(major,minor)`, `capsule(radius,height)`, `icosphere`, procedural `island(radius,height,depth,trees,rocks,tree_style,colors)`, `tree(height,style)`, `rock(radius,squash)`, `terrain(size,height,res,water)`. Each takes `position`, `rotate` (degrees XYZ), `scale`, `material`. Materials: `{"kind":"diffuse|plastic|metal|glass|emissive","color":..,"roughness":..,"ior":..,"emission":..,"density":..}`. Lights: `{"kind":"rect|sphere","position","target","size","radius","color","intensity"}`. Camera: `kind perspective/ortho, position, target, fov, aperture (depth of field), ortho_height`. Sky: `kind physical/gradient, zenith horizon ground, sun_elevation sun_azimuth sun_intensity sun_size`. Set `transparent:true` to composite a 3D object over 2D layers (see `floating-island`).

### Complete example 1 — minimal sunset (2D)

```json
{
  "name": "minimal-sunset", "size": "desktop", "palette": "ember-dusk", "seed": 3,
  "layers": [
    {"type": "sky", "stops": [[0, "@sky_top"], [0.6, "@sky_mid"], [1, "@horizon"]], "span": [0, 0.62]},
    {"type": "sun", "x": 0.5, "y": 0.55, "radius": 0.07},
    {"type": "ridge", "style": "jagged", "y": 0.62, "amplitude": 0.16, "color": "mix(@far,@horizon,0.3)", "haze": 0.2},
    {"type": "ridge", "style": "jagged", "y": 0.62, "amplitude": 0.22, "color": "@mid", "color_bottom": "@near", "peak": {"x": 0.3, "height": 0.7, "width": 0.2}},
    {"type": "water", "y": 0.62, "sun_x": 0.5}
  ],
  "post": {"vignette": 0.25, "bloom": 0.15}
}
```

### Complete example 2 — glossy 3D orbs

```json
{
  "name": "orbs", "size": "fhd", "palette": "arctic-glass",
  "layers": [{
    "type": "render3d",
    "camera": {"position": [0, 1.2, 6], "target": [0, 0.6, 0], "fov": 32},
    "sky": {"kind": "gradient", "zenith": "@shadow", "horizon": "@near", "ground": "@mid", "intensity": 0.8, "sun_elevation": 40},
    "materials": {
      "floor": {"kind": "diffuse", "color": "@mid"},
      "gold": {"kind": "metal", "color": "#f5c15a", "roughness": 0.15},
      "glass": {"kind": "glass", "color": "@glow", "ior": 1.5}
    },
    "objects": [
      {"shape": "plane", "material": "floor"},
      {"shape": "sphere", "radius": 0.6, "position": [-0.7, 0.6, 0], "material": "glass"},
      {"shape": "sphere", "radius": 0.45, "position": [0.7, 0.45, 0.3], "material": "gold"}
    ],
    "lights": [{"kind": "rect", "position": [-3, 4, 3], "target": [0, 0, 0], "size": [3, 3], "intensity": 4}],
    "fog": {"density": 0.06, "color": "@near"},
    "spp": 64
  }],
  "post": {"tonemap": "none", "vignette": 0.2}
}
```

More in `examples/`. Always run `lumen check` after editing; it tells you the exact key or colour that is wrong and lists the valid options.

---

## 5b. 2D game assets (pro indie quality)

Game presets are full, coherent **sets**: one light, one palette, consistent scale, and every asset exported three ways — individual transparent PNGs, an atlas / composite, and a JSON metadata file (frames, 9-slice margins, tile size, parallax factors, pivots). Never hand-draw game art with `shapes` when one of these fits.

### Which preset for which request

| Request | Preset | You get (with `-o out.png`) |
|---|---|---|
| side-scroller / parallax background, forest, day, "like Ori / Rayman" | `parallax-forest` | `out.png` composite preview; `out_1_sky … out_7_foreground.png` layers (sky static, the rest seamless in x); `out_5_light.png` light-shaft overlay; `out.json` with `parallax` factors (0 = static, 1 = moves with camera, >1 = foreground) |
| dark biome, cave, dungeon, night, glowing crystals, mushrooms | `parallax-crystal-cave` | same structure: back, far, mid, ground, spores, ceiling |
| platformer terrain / tiles you can build levels with | `platformer-tileset` | `out.png` atlas (8×5 tiles of 128 px); `out_<role>.png` per tile: `tl t t_2 tr l c c_2 c_3 r bl b b_2 br itl itr ibl ibr pl pm pr p1`; decorations `bush_a bush_b rock_a rock_b tuft_a tuft_b flowers mushrooms pebbles tree`; `out_preview.png` (a level built from the tiles); `out.json` with autotile rules and decoration pivots |
| top-down RPG / strategy tiles | `tileset` | 8 materials × 3 variants (`grass grass_2 grass_3 dirt … lava_3`), all seamless and mutually interchangeable; `out_preview.png` shows each material as a 3×3 random mix |
| inventory / loot / pickup icons | `rpg-icons` | 12 icons (gem, potion_red, potion_blue, coin, sword, shield, bow, scroll, key, chest, heart, mushroom) at 256 px; `out.png` sheet; `out_<item>.png`; `out.json` |
| HUD, menus, buttons, bars, slots | `ui-kit` | `panel tooltip button_{primary,secondary}_{normal,hover,pressed} bar_frame bar_fill_{health,mana,stamina} slot slot_selected checkbox_{off,on} slider_track slider_knob round_{play,pause,close}_{normal,pressed} divider header`; `out.json` has `nine_slice: [left, top, right, bottom]` per element |

Atlas presets are pixel-exact: `--size` is ignored for them (change `tile`, `cell` or `scale` in the layer instead). Parallax presets honour `--size` (e.g. `--size 3840x1080` for a wider loop, `--size phone` for a vertical game).

### Customising safely

```bash
lumen preset show parallax-forest > forest.json     # edit, then:
lumen check forest.json && lumen render forest.json -o out/forest.png
```

- **New variation**: `--seed N` re-rolls placement inside the same composition rules (clearings, groups, breathing room are enforced; it never becomes random clutter).
- **Focal point**: `focus` (0..1, x of the clearing where light falls and the player reads clearly) on `scenery` layers — keep the same value on all layers of a set.
- **Density**: `density` 0.3 (sparse, calm) … 0.8 (lush). Above 0.8 rarely looks better.
- **Depth**: `depth` 0 (near) … 1 (far) drives haze/desaturation; `haze` overrides; `mist` adds fog rising from the base; `blur` (px at 1080p) for depth-of-field foregrounds.
- **Colours**: every `scenery` / `terrain_tiles` / `ui_kit` layer takes hex or `@role` colours (`foliage`, `foliage_dark`, `trunk`, `rock`, `ground`, `grass`, `accent`, `emissive`, `haze_color`…). Keep far layers close to the sky colour (haze), near layers darkest and most saturated.
- **Sizes**: `terrain_tiles.tile` / `topdown_tiles.tile` (16–512), `icons.cell` (32–1024, designed at 256), `ui_kit.scale` (0.25–4).
- **Subsets**: `icons.items` picks and orders icons; `topdown_tiles.kinds` picks materials; `variants` 1–3.

### Lighting parameters (top-level `light`, shared by every game layer)

| key | meaning | typical |
|---|---|---|
| `angle` | where the light comes FROM, degrees (90 = above, 135 = upper-left, 45 = upper-right). Put the sun/moon disc on that side. | 120–140 |
| `elevation` | how frontal the light is for form shading (low = dramatic side light, high = flat) | 35–55 |
| `color`, `intensity` | key light (warm by day, cool & dim at night) | `#fff1d2`, 1.0 |
| `ambient`, `ambient_strength` | sky fill on up-facing / shadow sides (cool) | `#9cc6ff`, 0.35–0.45 |
| `bounce`, `bounce_strength` | warm light bounced up from the ground into undersides | 0.1–0.15 |
| `rim` | rim light on lit silhouette edges | 0.4–0.6 |
| `shadow`, `shadow_color`, `shadow_length` | cast-shadow opacity / tint / length (0 = from angle) | 0.5, dark blue |
| `ao` | contact & ambient occlusion | 0.6–0.75 |
| `terminator` | saturated band where light turns to shadow | 0.2–0.4 |

What the engine does with it: per-shape form shading from SDF height profiles (rim light, core shadow, hue-shifted terminator, sky ambient, ground bounce), soft cast shadows projected away from the light and blurred with distance, contact occlusion where objects meet the ground, layered foliage clusters shadowing each other, faceted rocks, point lights from emissive crystals with bloom, atmospheric perspective per layer, `light_shafts` god rays through gaps in the canopy, depth-of-field on foregrounds.

### Export formats

- PNG, 8-bit sRGB, premultiplied-correct alpha, dithered. Transparent for every layer/sprite except opaque backgrounds.
- `out.json`: `kind` (`parallax`, `platformer_autotile`, `topdown_tiles`, `icons`, `ui_kit`), `frames[]` (`name file x y w h role seamless nine_slice`), `tile_size`, `layers[]` (`name file parallax seamless_x`), pivots, light. Load the atlas + JSON in any engine (Godot AtlasTexture / NinePatchRect, Unity Sprite Editor borders, Phaser atlas frames).
- No text is ever rendered into assets (labels belong in the game's font renderer).

### Checking game assets

```bash
lumen inspect out.json                 # checks every exported asset of the render
lumen inspect layer.png --tile x       # seamless horizontally (parallax layer)
lumen inspect tile.png --tile xy       # seamless both ways (tile)
lumen inspect sprite.png --sprite      # transparent padding, fragments, silhouette readability
```

Seam score ≈1 means invisible; >3 is a visible seam. Fix "touches the border" by giving the sprite more room; "weak silhouette" by adding outline/rim (icons and UI already have them; small grass sprites may legitimately warn).

---

## 6. Design rules (the engine enforces many; you enforce the rest)

**Composition**
- One clear subject or focal point (a peak, the sun, a planet, one sculpture). Put it on a third (`x≈0.3` or `0.66`) or dead centre for symmetric scenes (synthwave, sunsets on water).
- Horizon on a third: `y≈0.6–0.7` for landscapes (sky-dominant) or `0.33–0.4` (ground-dominant). Never exactly through the middle unless reflecting water makes it symmetric on purpose.
- Depth in 3–5 layers: far (hazy, low contrast, lighter) → mid → near (darkest, most saturated). Use `haze`, `fog`, and colour roles `far → mid → near → ink`.
- Leave negative space (calm sky, empty water). Phone wallpapers need the top ~20 % calm (clock) and the bottom ~15 % calm (dock).

**Colour**
- Use palette roles, not random hex. One palette per image. At most one or two accent colours.
- Light comes from one place: keep `sun.x`, `ridge.light_x`, `clouds.light_x`, `water.sun_x` consistent.

**Restraint — never do these**
- Random scribbles, random lines, confetti, scattered unrelated shapes, noise for its own sake.
- Clutter: more than ~6 subjects, more than 3 suns/planets, overlapping objects that fight for attention, >2500 stars.
- Text, watermarks, signatures, UI chrome — unless the user explicitly asks for text.
- Muddy colours (mixing complementary hues into grey), pure #000000 skies with nothing in them, neon on neon everywhere.
- Banding (Lumen dithers automatically; don't post-process to 8-bit with your own tools and then add gradients), jaggies (don't draw with non-AA tools), over-sharpened noise.
- Empty images: a lone gradient is not a wallpaper. Every image needs a recognisable subject.

---

## 7. Quality checklist (do this before sending)

1. `lumen check scene.json` → `ok`. Game sets: `lumen inspect out.json` → every asset `ok`.
2. Render, then `lumen inspect out.png` → verdict `ok`. If `review`, fix the named issue (too dark → raise `post.exposure` or lighter palette; busy → remove layers/lower counts; flat → add a subject or contrast between far and near layers).
3. **Look at the image yourself** (open/view it). Ask: Can I name the subject in three words? Is there one focal point? Is anything cut off awkwardly at the frame edge? Any obvious artefact (hard seams, stripes, black corners, blown-out white areas)? Would someone actually set this as their wallpaper?
4. Correct size and aspect for the device asked for. For phones, the subject sits in the middle third.
5. Send the PNG (lossless). Mention the preset/palette/seed so the user can ask for variations (“same scene, seed 12”).

If two iterations don't fix a problem, switch to a different preset or palette instead of piling on changes.

---

## 8. No renderer available? Write your own code (techniques)

Implement the same pipeline in any language. Work in **linear float RGB**, composite layers with premultiplied alpha, then tone-map, convert to sRGB, **dither**, and quantise.

- **Gradients**: interpolate colours in OKLab (not sRGB) for clean, non-muddy transitions; ease with smoothstep.
- **Anti-aliasing**: compute coverage analytically from signed distance (`alpha = clamp(0.5 - d, 0, 1)` with `d` in pixels), or supersample 3–4× and box-downsample.
- **Silhouettes** (mountains, dunes, hills): a 1D height function per column — overlapping triangular peaks + small fractal detail for mountains; skewed sawtooth smoothed for dunes; fBm for hills. Fill below the line; colour by depth; lighter + hazier for far layers.
- **Noise**: gradient (Perlin) noise, fBm (sum of octaves, gain 0.5), ridged (`1-|n|`) for crests, domain warp (`fbm(p + fbm(p))`) for clouds/nebulae. Always *mask* noise to a region (a cloud band, a nebula ellipse) so it never becomes full-frame static.
- **Reflections**: for water below horizon `yh`, sample the image at `(x + ripple, 2*yh - y)`, blend with water colour using a Fresnel-like weight (more reflective near the horizon).
- **SDF ray-marching** (3D without a tracer): march `t += sdf(p)` until `< 1e-3`; normal = central-difference gradient; light = Lambert sun with soft shadow (`min(k*sdf/t)` along the light ray) + sky ambient × ambient occlusion; one reflection bounce for metals; ACES tone map.
- **2D lighting for game art**: give every shape a signed distance `d`; height = profile(−d) (bevel, dome, chamfer); normal = (∂h/∂x, ∂h/∂y, 1) normalised; shade = albedo × (light·max(N·L) + sky ambient·(up-facing) + ground bounce·(down-facing)) × occlusion, plus Blinn specular for metal/glass, a rim term on silhouette pixels facing the light, an outline from the union SDF, and a drop/cast shadow = blurred silhouette offset away from the light. Far layers: lerp towards the haze colour and desaturate. Tiles: make every noise/voronoi periodic with the tile size and keep variant details away from the borders.
- **Tone map & output**: ACES or a soft shoulder, then sRGB transfer, add ±1 LSB triangular dither, round to 8-bit. Add a subtle vignette (≤0.3) and film grain (≤0.02).

### Reference snippet (Python, numpy + Pillow) — a clean mountain sunset in ~40 lines

```python
import numpy as np
from PIL import Image
W, H = 1920, 1080
rng = np.random.default_rng(7)
def hexc(h): c = np.array([int(h[i:i+2], 16) for i in (1, 3, 5)]) / 255; return np.where(c <= .04045, c/12.92, ((c+.055)/1.055)**2.4)
def smooth(e0, e1, x): t = np.clip((x-e0)/(e1-e0), 0, 1); return t*t*(3-2*t)
y, x = np.mgrid[0:H, 0:W].astype(np.float32) + .5
img = np.zeros((H, W, 3), np.float32)
# sky gradient (linear-light lerp is fine for 2 stops close in hue)
t = smooth(0, .62*H, y)[..., None]
img[:] = hexc("#1b1f3b") * (1-t) + hexc("#f08a5d") * t
# sun + glow
d = np.hypot(x - .5*W, y - .55*H); r = .07*H
img += hexc("#ff9e64") * (.5/(1 + ((np.maximum(d-r, 0))/(r*1.2))**2))[..., None]
a = np.clip(r - d + .5, 0, 1)[..., None]; img = img*(1-a) + hexc("#ffd29d")*a
# mountain ranges: overlapping triangular peaks + small detail, far to near
def range_(base, amp, n, col, haze):
    xs = np.arange(W) + .5; h = np.zeros(W)
    for cx, ph, sl in zip(rng.uniform(-.1, 1.1, n)*W, rng.uniform(.4, 1, n), rng.uniform(1.2, 2.4, n)):
        h = np.maximum(h, ph - np.abs(xs - cx)/(W*.5)*sl)
    h += np.convolve(rng.normal(0, .02, W), np.ones(9)/9, 'same')
    edge = base*H - amp*H*np.clip(h, 0, 1.2)
    cov = np.clip(y - edge[None, :] + .5, 0, 1)[..., None]
    c = col*(1-haze) + hexc("#f08a5d")*haze
    return cov, c
for base, amp, n, col, hz in [(.62, .18, 9, hexc("#8a5a83"), .35), (.62, .26, 6, hexc("#5a3d6b"), .1), (.62, .12, 7, hexc("#2d2346"), 0)]:
    cov, c = range_(base, amp, n, col, hz); img = img*(1-cov) + c*cov
# lake reflection
yh = int(.62*H); src = img[:yh][::-1]; k = min(H-yh, yh)
img[yh:yh+k] = src[:k]*.65 + hexc("#3b2f5c")*.35
# tone map, sRGB, dither, save
img = img/(1+img*.15)
s = np.where(img <= .0031308, img*12.92, 1.055*np.power(np.clip(img, 0, 1), 1/2.4) - .055)
s = s*255 + rng.uniform(-.5, .5, s.shape) + rng.uniform(-.5, .5, s.shape)
Image.fromarray(np.clip(s.round(), 0, 255).astype(np.uint8)).save("sunset.png")
```

Apply the same checklist (section 7) to anything you write by hand.

---

## 9. Troubleshooting

| Symptom | Fix |
|---|---|
| `error: unknown key 'colour'` | use the listed key (`color`); `lumen check` prints valid keys |
| `unknown palette role '@sky'` | use one of the 15 roles (`@sky_top`, `@sky_mid`, …) |
| black/empty corners | first layer must be `sky` or `fill` (or opaque `render3d`) |
| 3D too slow | `--preview`, `--spp 24`, or `--size fhd` instead of 4K |
| 3D noisy | raise `spp` (64–128); keep `denoise: true` |
| image too busy (`inspect` says busy) | fewer layers, lower star `count`, less `streaks`, remove a ridge |
| washed out / flat | darker near layers, add `post.contrast: 0.05–0.1`, stronger `light` |

| tile/layer has a seam (`inspect --tile`) | keep `tile: true` on scenery layers; for custom textures use periodic noise only |
| game sprite clipped at the edge | `inspect --sprite` names it; give more padding / smaller `cell` content |
| atlas ignores `--size` | by design: change `tile`, `cell` or `scale` |

Engine: Rust (rayon, serde, png). Python fallback: numpy + Pillow. By **AmPa Studio**, MIT licence.
