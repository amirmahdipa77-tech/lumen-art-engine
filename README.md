<div align="center">

# Lumen Art Engine

**Rust engine + AI skill for meaningful, clean, high-end 2D/3D wallpapers and 2D game art.**
Any AI with a code sandbox can use it — strong or small models get clean results.

by **AmPa Studio** · MIT

[English](#what-it-is) · [فارسی](#فارسی)

<img src="gallery/mountain-lake-sunset.jpg" width="100%" alt="mountain lake sunset">

</div>

## Gallery

Every image below is produced by one command (`lumen preset render <name>`), straight from the engine, no manual editing.

| | |
|---|---|
| <img src="gallery/glass-sculpture.jpg" alt="glass sculpture (3D)"> **glass-sculpture** · path-traced 3D | <img src="gallery/floating-island.jpg" alt="floating island (3D)"> **floating-island** · 3D + 2D sky |
| <img src="gallery/aurora-peaks.jpg" alt="aurora peaks"> **aurora-peaks** | <img src="gallery/ringed-planet.jpg" alt="ringed planet"> **ringed-planet** |
| <img src="gallery/synthwave-horizon.jpg" alt="synthwave"> **synthwave-horizon** | <img src="gallery/iso-room.jpg" alt="isometric room (3D)"> **iso-room** · isometric 3D |
| <img src="gallery/ocean-dusk.jpg" alt="ocean dusk"> **ocean-dusk** | <img src="gallery/paper-dunes.jpg" alt="paper dunes"> **paper-dunes** |
| <img src="gallery/misty-forest.jpg" alt="misty forest"> **misty-forest** | <img src="gallery/bauhaus-sun.jpg" alt="bauhaus"> **bauhaus-sun** |

**2D game art** — lit, coherent sets with one light; every asset exported as transparent PNGs + atlas + JSON metadata

<img src="gallery/parallax-forest.jpg" width="100%" alt="parallax forest"> **parallax-forest** · 6 seamless parallax layers + light-shaft overlay: lit mountains, layered foliage with lit/shadow sides, cast shadows, contact occlusion, pond with reflections, depth-of-field foreground

<img src="gallery/parallax-crystal-cave.jpg" width="100%" alt="crystal cave"> **parallax-crystal-cave** · dark biome: emissive crystals and mushrooms that bloom and light the rock around them, drifting spores

| | |
|---|---|
| <img src="gallery/platformer-level.jpg" alt="platformer level"> **platformer-tileset** · a level built only from its 21 autotiles + decorations | <img src="gallery/platformer-tileset.jpg" alt="platformer atlas"> the atlas: 9-slice, inner corners, platforms, centre variants, decorations |
| <img src="gallery/rpg-icons.jpg" alt="rpg icons"> **rpg-icons** · 12 icons, one light, specular, rim light, outline, drop shadow | <img src="gallery/ui-kit.jpg" alt="ui kit"> **ui-kit** · 9-slice panels, buttons in 3 states, bars, slots, toggles |
| <img src="gallery/tileset.jpg" alt="top-down tiles"> **tileset** · top-down, 8 materials × 3 seamless variants (shown mixed 3×3) | <img src="gallery/parallax-layers.jpg" alt="parallax layers"> the separate parallax layers of `parallax-forest` |

## What it is

Lumen turns a small **declarative JSON scene** (or a named preset) into a finished image. You describe *what* is in the picture — a sky, a sun, a mountain range, a lake, a planet, a 3D still life — and the engine takes care of *how*: composition, anti-aliasing, perceptual colour mixing, lighting, tone mapping and dithering. That design is what lets weak models produce clean output: they choose a preset, change a few safe parameters, validate, render, inspect.

- **Meaningful, never random** — every layer is a recognisable thing (mountains, water, aurora, forest, planet, clouds…), noise is always masked and purposeful.
- **Clean by construction** — curated palettes with 15 semantic roles, OKLab gradients, exact-area AA, blue-noise star fields, dithered 8-bit output (no banding), restraint limits and a validator with actionable messages.
- **2D and 3D** — semantic 2D layers + vector shapes, and a CPU path tracer (BVH, glass/metal/plastic, area lights, sky + sun, DOF, fog, ACES, edge-aware denoiser) that composites with 2D layers.
- **Pro 2D game assets** — a shared 2D lighting model (form shading with rim light and terminator, soft cast shadows, contact occlusion, bevel normals, god rays, atmospheric perspective, bloom on emissives) drives lit parallax environments, autotile platformer terrain, top-down tiles with variants, item icons and 9-slice UI kits. Each set exports per-asset PNGs, an atlas and JSON (frames, 9-slice margins, tile size, parallax factors), and `lumen inspect out.json` checks seams, padding and silhouette readability.
- **Fast** — rayon-parallel; 2D wallpapers render at 4K in seconds on 2 cores; 3D at 1080p in 15–60 s.
- **Works everywhere** — static Linux binaries, macOS, Windows; build from source; or a pure-Python renderer (numpy + Pillow) for sandboxes without Rust.

## Quick start

```bash
# 1) prebuilt binary (Linux x86_64 shown; see SKILL.md for other platforms)
curl -fsSL -o lumen https://github.com/amirmahdipa77-tech/lumen-art-engine/releases/latest/download/lumen-x86_64-unknown-linux-musl
chmod +x lumen

# 2) or build from source
cargo build --release   # -> target/release/lumen

# render
./lumen preset list
./lumen preset render aurora-peaks --size phone -o aurora.png
./lumen preset render mountain-lake-sunset --palette golden-hour --seed 12 --size 4k -o lake.png
./lumen render examples/minimal-sunset.json -o sunset.png
./lumen check my-scene.json      # validate with precise error messages
./lumen inspect sunset.png       # contrast / exposure / clutter report
```

**Python fallback** (no Rust needed):

```bash
pip install -r python/requirements.txt
cd python && python -m lumen_py preset render misty-forest --size desktop -o forest.png
```

## For AI agents

Load **[`SKILL.md`](SKILL.md)**. It contains the fallback chain with exact commands (download → build → Python → write-your-own), a request-to-preset mapping table, the scene authoring guide with complete examples, the design rules, a pre-send quality checklist, and a compact reference implementation for sandboxes where nothing else runs.

## CLI

| command | |
|---|---|
| `lumen render <scene.json> -o out.png [--size S \| --width W --height H] [--spp N] [--seed N] [--palette P] [--preview]` | render a scene |
| `lumen preset list [--json]` · `preset render <name> …` · `preset show <name>` | built-in presets |
| `lumen palette list [--json]` · `palette show <name>` | 16 curated palettes |
| `lumen check <scene.json>` | validate (exit 1 on errors) |
| `lumen inspect <image.png> [--json] [--tile x\|xy] [--sprite]` · `inspect out.json` | quality report; game checks: seams, padding, silhouettes (pass a render's `.json` to check every asset) |
| `lumen schema` | JSON Schema of the scene format (generated from the engine) |
| `lumen sizes` | `phone`, `phone-hd`, `android`, `tablet`, `fhd`, `desktop`, `4k`, `ultrawide`, `square`, `preview`… |

## Scene format (short)

```json
{
  "size": "desktop", "palette": "ember-dusk", "seed": 3,
  "layers": [
    {"type": "sky", "stops": [[0, "@sky_top"], [0.6, "@sky_mid"], [1, "@horizon"]], "span": [0, 0.62]},
    {"type": "sun", "x": 0.5, "y": 0.55, "radius": 0.07},
    {"type": "ridge", "style": "jagged", "y": 0.62, "amplitude": 0.22, "color": "@mid", "peak": {"x": 0.3, "height": 0.7}},
    {"type": "water", "y": 0.62, "sun_x": 0.5}
  ],
  "post": {"vignette": 0.25, "bloom": 0.15}
}
```

Layer types: `fill sky glow sun stars ridge water clouds aurora fog grid planet nebula forest shapes tileset render3d`, and for game art `scenery light_shafts terrain_tiles topdown_tiles icons ui_kit` (with a top-level `light`). Colours are palette roles (`@sky_top`, `@mid`, `@accent`…), hex, `mix(a,b,t)` or `shade(a,k)`. Full reference: [`SKILL.md`](SKILL.md) and `lumen schema` ([`schema.json`](schema.json)).

## Repository layout

```
crates/lumen-core   engine: colour/OKLab, palettes, noise, canvas & blending, AA rasteriser,
                    semantic 2D layers, vector shapes, seamless tiles, path tracer (BVH, PBR,
                    denoiser), post-processing, validator, quality inspector
  src/game/         2D lighting model, parallax environments, autotile terrain, top-down
                    tiles, lit SDF parts (icons, UI), sprite sheets + metadata
crates/lumen-cli    the `lumen` command
presets/            built-in scenes (embedded in the binary, shared with the Python renderer)
palettes/           curated palettes (15 roles each)
python/lumen_py     pure-Python reference renderer (numpy + Pillow)
examples/           hand-written scene files
tools/gen_presets.py  source of the wallpaper presets (game presets are hand-written JSON)
tools/make_gallery.py renders the game-art gallery with a lumen binary
gallery/            renders shown above
SKILL.md            the AI skill
```

## Releases

Pushing a `v*` tag runs `.github/workflows/release.yml`, which builds `lumen` for Linux x86_64/aarch64 (static musl), macOS arm64/x86_64 and Windows x86_64 and attaches them (plus SHA-256 files) to the GitHub Release as `lumen-<target>[.exe]`.

## Known limitations

- CPU only; very large 3D renders (4K, high spp) take minutes.
- The Python renderer's 3D is a simplified ray-marcher (no global illumination; procedural meshes approximated) and renders 3D at ≤960 px internally.
- No text rendering by design.
- Game layers (`scenery`, `light_shafts`, `terrain_tiles`) are Rust-only; the Python renderer covers `topdown_tiles`, `icons` and `ui_kit` (see SKILL.md). Use the prebuilt binary for the parallax and platformer presets.
- Game art is stylised (painterly-clean vector look), not pixel art; character sprites/animation are not included yet.

---

## فارسی

<div dir="rtl">

### لومن چیست؟

**Lumen** یک موتور گرافیکی نوشته‌شده با Rust به‌همراه یک «مهارت» (Skill) برای هوش مصنوعی است که با آن می‌توان والپیپرهای دوبعدی و سه‌بعدیِ **معنادار، تمیز و حرفه‌ای** و همچنین **دارایی‌های بازی دوبعدی** (تایل‌های بدون درز، آیکون آیتم‌ها، پس‌زمینه‌های پارالاکس و کیت رابط کاربری) ساخت. هر هوش مصنوعی‌ای که به یک محیط اجرای کد (سندباکس) دسترسی داشته باشد — چه مدل قوی و چه مدل ضعیف — می‌تواند از آن استفاده کند.

### چرا خروجی همیشه تمیز است؟

- صحنه‌ها **اعلانی** هستند: فقط می‌گویید «آسمان، خورشید، رشته‌کوه، دریاچه»؛ موتور ترکیب‌بندی، ضدپله‌ای‌شدن (Anti-aliasing)، ترکیب رنگ ادراکی (OKLab)، نورپردازی، تون‌مپینگ و دیترینگ را انجام می‌دهد.
- **پریست‌ها و پالت‌های منتخب** (۱۶ پالت با ۱۵ نقش رنگی) باعث می‌شوند رنگ‌ها همیشه هماهنگ باشند.
- **اعتبارسنج** (`lumen check`) خطاها را دقیق و قابل‌فهم گزارش می‌دهد و **بازرس کیفیت** (`lumen inspect`) تصویر خالی، تاریک، شلوغ یا سوخته را تشخیص می‌دهد.
- هیچ‌وقت نویز تصادفی، خط‌خطی، شلوغی یا تصویر خالی تولید نمی‌شود.

### زنجیرهٔ جایگزین (Fallback)

۱. دانلود باینری آمادهٔ `lumen` از بخش Releases (لینوکس، مک، ویندوز)
۲. در صورت عدم دسترسی: ساخت از سورس با `cargo build --release`
۳. اگر Rust اجرا نشد: رندرر پایتونی `lumen_py` که فقط به numpy و Pillow نیاز دارد و همان فایل‌های صحنه را می‌خواند
۴. و در نهایت: نوشتن کد بر اساس تکنیک‌های مستند در `SKILL.md`

### شروع سریع

</div>

```bash
./lumen preset list
./lumen preset render aurora-peaks --size phone -o aurora.png
./lumen preset render mountain-lake-sunset --palette golden-hour --seed 12 --size 4k -o lake.png
cd python && python -m lumen_py preset render misty-forest -o forest.png
```

<div dir="rtl">

### پریست‌ها

والپیپرها: غروب دریاچه و کوه‌های لوپلی، سینت‌ویو، شفق قطبی بر قله‌های برفی، سیارهٔ حلقه‌دار و سحابی، تپه‌های شنی کاغذی، اقیانوس در غروب، جنگل مه‌آلود، ترکیب هندسی باهاوس، مجسمهٔ شیشه و کروم (سه‌بعدی)، جزیرهٔ معلق (سه‌بعدی)، اتاق ایزومتریک (سه‌بعدی).
دارایی‌های بازی (نسخهٔ ۰٫۲): یک سیستم نورپردازی دوبعدی مشترک (سایه‌روشن حجمی با نور لبه و خط مرز سایه، سایهٔ افکندهٔ نرم روی زمین، انسداد محیطی در محل تماس، نرمال‌های اریب، پرتوهای نور خدایی، پرسپکتیو جوّی و درخشش اجسام نورانی) که این مجموعه‌ها را می‌سازد:

- **parallax-forest**: شش لایهٔ پارالاکسِ بدون درز (آسمان، کوه‌های نورپردازی‌شده، جنگل دور، درختان با شاخ‌وبرگ لایه‌لایه، زمین نزدیک با سنگ و برکه و انعکاس، پیش‌زمینهٔ محو) به‌اضافهٔ لایهٔ پرتو نور
- **parallax-crystal-cave**: بیوم تاریک غار با کریستال‌ها و قارچ‌های درخشان که سنگ‌های اطراف را روشن می‌کنند
- **platformer-tileset**: ۲۱ تایل خودکار (۹-تکه، گوشه‌های داخلی، سکوهای شناور، تنوع مرکزی) + تزئینات + پیش‌نمایش مرحله
- **tileset**: تایل‌های بالا-به-پایین، ۸ جنس × ۳ تنوع بدون درز
- **rpg-icons**: ۱۲ آیکون با نور یکسان از بالا-چپ، براقیت، نور لبه، خط دور و سایه
- **ui-kit**: پنل‌ها و دکمه‌ها (عادی/هاور/فشرده)، نوارها، اسلات‌ها، آمادهٔ ۹-تکه

هر مجموعه فایل PNG شفاف برای هر دارایی، اطلس/تصویر ترکیبی و فایل JSON (فریم‌ها، حاشیه‌های ۹-تکه، اندازهٔ تایل، ضریب پارالاکس) خروجی می‌دهد و `lumen inspect out.json` درز، حاشیهٔ شفاف و خوانایی سیلوئت را بررسی می‌کند. در تصاویر هیچ متنی رندر نمی‌شود.

برای عامل‌های هوش مصنوعی، فایل **SKILL.md** را بارگذاری کنید؛ شامل جدول انتخاب پریست بر اساس درخواست کاربر، راهنمای نوشتن صحنه، قوانین طراحی و چک‌لیست کیفیت است.

ساخته‌شده توسط **AmPa Studio** — مجوز MIT

</div>
