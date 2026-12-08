//! Game UI kit: 9-slice-ready panels, buttons in normal/hover/pressed states, bars with separate
//! fills, inventory slots, checkbox, slider, round buttons, tooltip. Lit SDF parts (one light),
//! no text. Exported as an atlas + one PNG per element + JSON with 9-slice margins.

use super::parts::*;
use super::sheet::{blit, Frame, SheetOut};
use super::*;
use crate::canvas::Canvas;
use crate::color::Rgb;
use crate::layers2d::Ctx;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct UiKit {
    /// panel body colour
    pub panel: String,
    /// frame / trim colour (metal)
    pub trim: String,
    /// primary button colour
    pub primary: String,
    /// secondary button colour
    pub secondary: String,
    pub health: String,
    pub mana: String,
    pub stamina: String,
    /// scale of the whole kit (1 = default pixel sizes)
    pub scale: f32,
    pub seed: u32,
}
impl Default for UiKit {
    fn default() -> Self {
        UiKit {
            panel: "#2b3350".into(),
            trim: "#d9a441".into(),
            primary: "#3f8cff".into(),
            secondary: "#3fbf6a".into(),
            health: "#e5394f".into(),
            mana: "#3d86ff".into(),
            stamina: "#f2b632".into(),
            scale: 1.0,
            seed: 0,
        }
    }
}

const W: usize = 1024;
const H: usize = 1024;

pub fn atlas_size(l: &UiKit) -> (usize, usize) {
    let k = l.scale.clamp(0.25, 4.0);
    ((W as f32 * k) as usize, (H as f32 * k) as usize)
}

struct Item {
    name: String,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    nine: Option<[usize; 4]>,
    role: String,
    parts: Vec<Part>,
    shadow: bool,
}

fn lighten(c: Rgb, k: f32) -> Rgb {
    c.mix(Rgb::WHITE, k)
}

/// Raised / hovered / pressed button parts in a w x h frame.
fn button(c: Rgb, w: f32, h: f32, state: &str) -> Vec<Part> {
    let pad = 10.0;
    let r = (h - 2.0 * pad) * 0.32;
    let press = if state == "pressed" { 4.0 } else { 0.0 };
    let base = match state {
        "hover" => lighten(c, 0.18),
        "pressed" => c.scale(0.78),
        _ => c,
    };
    let mut v = vec![];
    // dark lip under the cap (the button's side), disappears when pressed
    v.push(Part::new(rrect(pad, pad + 6.0, w - pad, h - pad, r), c.scale(0.45)).profile(Profile::Bevel, 4.0).grad(0.0));
    v.push(Part::new(rrect(pad, pad + press, w - pad, h - pad - 6.0 + press, r), base).profile(Profile::Bevel, 9.0).spec(0.35, 22.0).grad(0.35));
    // glossy top band
    v.push(Part::new(rrect(pad + 8.0, pad + 4.0 + press, w - pad - 8.0, pad + (h - 2.0 * pad) * 0.42 + press, r * 0.7), Rgb::WHITE).deco().alpha(if state == "pressed" { 0.08 } else { 0.2 }).profile(Profile::Facet([0.0, -0.2, 1.0]), 0.0).spec(0.0, 1.0));
    if state == "hover" {
        v.push(Part::new(Box::new(move |x, y| (sdf::rrect(x, y, w * 0.5, h * 0.5 - 3.0, w * 0.5 - pad - 1.5, h * 0.5 - pad - 4.0, r)).abs() - 1.6), lighten(c, 0.7)).deco().emissive(0.4).profile(Profile::Facet([0.0, 0.0, 1.0]), 0.0));
    }
    v
}

pub fn render(l: &UiKit, ctx: &Ctx) -> Result<SheetOut, String> {
    let k = l.scale.clamp(0.25, 4.0);
    let (aw, ah) = atlas_size(l);
    let lit = ctx.light.resolve(ctx)?;
    let panel = ctx.c(&l.panel)?;
    let trim = ctx.c(&l.trim)?;
    let prim = ctx.c(&l.primary)?;
    let sec = ctx.c(&l.secondary)?;
    let fills = [("health", ctx.c(&l.health)?), ("mana", ctx.c(&l.mana)?), ("stamina", ctx.c(&l.stamina)?)];
    let mut items: Vec<Item> = vec![];
    let mut add = |name: &str, x: usize, y: usize, w: usize, h: usize, nine: Option<[usize; 4]>, role: &str, parts: Vec<Part>, shadow: bool| {
        items.push(Item { name: name.into(), x, y, w, h, nine, role: role.into(), parts, shadow });
    };
    // --- big panel (9-slice): metal trim, recessed body, corner studs
    {
        let (w, h) = (400.0, 400.0);
        let mut v = vec![];
        v.push(Part::new(rrect(12.0, 12.0, w - 12.0, h - 12.0, 30.0), trim).metal().profile(Profile::Bevel, 10.0).spec(0.8, 30.0));
        v.push(Part::new(rrect(30.0, 30.0, w - 30.0, h - 30.0, 18.0), panel).profile(Profile::Inset, 10.0).grad(0.2).spec(0.1, 10.0).deco());
        v.push(Part::new(Box::new(move |x, y| (sdf::rrect(x, y, w * 0.5, h * 0.5, w * 0.5 - 40.0, h * 0.5 - 40.0, 12.0)).abs() - 1.0), lighten(panel, 0.25)).deco().alpha(0.5).profile(Profile::Facet([0.0, 0.0, 1.0]), 0.0));
        for (sx, sy) in [(30.0, 30.0), (w - 30.0, 30.0), (30.0, h - 30.0), (w - 30.0, h - 30.0)] {
            v.push(Part::new(circle(sx, sy, 11.0), lighten(trim, 0.15)).metal().profile(Profile::Dome, 11.0).deco());
        }
        add("panel", 0, 0, 400, 400, Some([64, 64, 64, 64]), "panel", v, true);
    }
    // --- tooltip / small panel (light parchment-ish slate)
    {
        let (w, h) = (240.0, 150.0);
        let body = panel.mix(Rgb::new(0.6, 0.65, 0.8), 0.25);
        let v = vec![
            Part::new(rrect(10.0, 10.0, w - 10.0, h - 10.0, 18.0), body.scale(0.6)).profile(Profile::Bevel, 4.0),
            Part::new(rrect(14.0, 14.0, w - 14.0, h - 14.0, 14.0), body).profile(Profile::Bevel, 6.0).grad(0.3).spec(0.2, 16.0),
            Part::new(rrect(22.0, 20.0, w - 22.0, 24.0, 2.0), lighten(body, 0.5)).deco().alpha(0.5).profile(Profile::Facet([0.0, 0.0, 1.0]), 0.0),
        ];
        add("tooltip", 0, 410, 240, 150, Some([36, 36, 36, 36]), "panel", v, true);
    }
    // --- buttons: 2 colours x 3 states (9-slice)
    let (bw, bh) = (280usize, 110usize);
    for (ci, (cname, col)) in [("primary", prim), ("secondary", sec)].iter().enumerate() {
        for (si, st) in ["normal", "hover", "pressed"].iter().enumerate() {
            let x = 410 + ci * (bw + 14);
            let y = si * (bh + 10);
            add(&format!("button_{}_{}", cname, st), x, y, bw, bh, Some([44, 34, 44, 40]), &format!("button:{}", st), button(*col, bw as f32, bh as f32, st), true);
        }
    }
    // --- bars: frame + fills (9-slice horizontally)
    {
        let (w, h) = (420.0, 56.0);
        let v = vec![
            Part::new(rrect(6.0, 6.0, w - 6.0, h - 6.0, 20.0), trim).metal().profile(Profile::Bevel, 6.0).spec(0.8, 30.0),
            Part::new(rrect(14.0, 14.0, w - 14.0, h - 14.0, 13.0), Rgb::new(0.03, 0.035, 0.06)).profile(Profile::Inset, 6.0).deco(),
        ];
        add("bar_frame", 0, 580, 420, 56, Some([30, 0, 30, 0]), "bar", v, false);
        for (i, (fname, fc)) in fills.iter().enumerate() {
            let (fw, fh) = (392.0, 28.0);
            let fc = *fc;
            let v = vec![
                Part::new(rrect(0.0, 0.0, fw, fh, 13.0), fc).profile(Profile::Cylinder(0.0), 14.0).spec(0.6, 26.0).grad(0.0),
                Part::new(rrect(8.0, 4.0, fw - 8.0, 10.0, 3.0), Rgb::WHITE).deco().alpha(0.35).profile(Profile::Facet([0.0, 0.0, 1.0]), 0.0).spec(0.0, 1.0),
            ];
            add(&format!("bar_fill_{}", fname), 14, 646 + i * 40, 392, 28, Some([16, 0, 16, 0]), "bar_fill", v, false);
        }
    }
    // --- inventory slots: normal / selected
    for (i, sel) in [false, true].iter().enumerate() {
        let (w, h) = (128.0, 128.0);
        let mut v = vec![
            Part::new(rrect(8.0, 8.0, w - 8.0, h - 8.0, 18.0), if *sel { lighten(trim, 0.1) } else { panel.mix(trim, 0.25) }).metal().profile(Profile::Bevel, 6.0).spec(0.6, 26.0),
            Part::new(rrect(18.0, 18.0, w - 18.0, h - 18.0, 12.0), panel.scale(0.55)).profile(Profile::Inset, 10.0).deco(),
        ];
        if *sel {
            v.push(Part::new(Box::new(move |x, y| (sdf::rrect(x, y, w * 0.5, h * 0.5, w * 0.5 - 21.0, h * 0.5 - 21.0, 10.0)).abs() - 2.0), lighten(trim, 0.6)).deco().emissive(0.6).profile(Profile::Facet([0.0, 0.0, 1.0]), 0.0));
        }
        add(if *sel { "slot_selected" } else { "slot" }, 440 + i * 140, 400, 128, 128, Some([30, 30, 30, 30]), "slot", v, true);
    }
    // --- checkbox off / on
    for (i, on) in [false, true].iter().enumerate() {
        let (w, h) = (88.0, 88.0);
        let mut v = vec![
            Part::new(rrect(8.0, 8.0, w - 8.0, h - 8.0, 16.0), trim).metal().profile(Profile::Bevel, 6.0).spec(0.7, 28.0),
            Part::new(rrect(18.0, 18.0, w - 18.0, h - 18.0, 9.0), panel.scale(0.6)).profile(Profile::Inset, 7.0).deco(),
        ];
        if *on {
            v.push(Part::new(Box::new(|x, y| sdf::taper(x, y, 28.0, 45.0, 40.0, 58.0, 5.5, 5.5).min(sdf::taper(x, y, 40.0, 58.0, 62.0, 30.0, 5.5, 5.5))), sec).profile(Profile::Dome, 6.0).spec(0.5, 24.0).deco());
        }
        add(if *on { "checkbox_on" } else { "checkbox_off" }, 720 + i * 100, 400, 88, 88, None, "toggle", v, true);
    }
    // --- slider track (9-slice) + knob
    {
        let (w, h) = (320.0, 40.0);
        let v = vec![
            Part::new(rrect(8.0, 12.0, w - 8.0, h - 12.0, 8.0), Rgb::new(0.04, 0.045, 0.08)).profile(Profile::Inset, 5.0),
            Part::new(rrect(10.0, 14.0, w * 0.55, h - 14.0, 6.0), prim).profile(Profile::Cylinder(0.0), 6.0).spec(0.6, 26.0).deco(),
        ];
        add("slider_track", 440, 540, 320, 40, Some([16, 0, 16, 0]), "slider", v, false);
        let v = vec![
            Part::new(circle(36.0, 36.0, 26.0), lighten(trim, 0.1)).metal().profile(Profile::Dome, 26.0).spec(0.9, 40.0),
            Part::new(circle(36.0, 36.0, 9.0), trim.scale(0.7)).metal().profile(Profile::Inset, 5.0).deco(),
        ];
        add("slider_knob", 770, 530, 72, 72, None, "slider", v, true);
    }
    // --- round buttons: normal / pressed (with simple glyph shapes: play, pause, close — symbols, not text)
    for (i, glyph) in ["play", "pause", "close"].iter().enumerate() {
        for (j, pressed) in [false, true].iter().enumerate() {
            let s = 100.0;
            let press = if *pressed { 3.0 } else { 0.0 };
            let col = if *glyph == "close" { Rgb::from_hex("#e2484f").unwrap() } else { prim };
            let base = if *pressed { col.scale(0.78) } else { col };
            let mut v = vec![
                Part::new(circle(50.0, 54.0, 40.0), col.scale(0.45)).profile(Profile::Bevel, 4.0),
                Part::new(circle(50.0, 50.0 + press, 40.0), base).profile(Profile::Dome, 40.0).spec(0.6, 30.0),
            ];
            let gc = Rgb::new(0.97, 0.97, 1.0);
            let g: Sdf = match *glyph {
                "play" => poly(vec![[40.0, 32.0 + press], [70.0, 50.0 + press], [40.0, 68.0 + press]]),
                "pause" => union(rrect(36.0, 32.0 + press, 46.0, 68.0 + press, 3.0), rrect(54.0, 32.0 + press, 64.0, 68.0 + press, 3.0)),
                _ => Box::new(move |x, y| sdf::taper(x, y, 36.0, 36.0 + press, 64.0, 64.0 + press, 5.0, 5.0).min(sdf::taper(x, y, 64.0, 36.0 + press, 36.0, 64.0 + press, 5.0, 5.0))),
            };
            v.push(Part::new(offset(g, -1.0), gc).profile(Profile::Dome, 5.0).spec(0.3, 20.0).deco());
            add(&format!("round_{}_{}", glyph, if *pressed { "pressed" } else { "normal" }), 420 + (i * 2 + j) * 100, 620, 100, 100, None, "round_button", v, true);
            let _ = s;
        }
    }
    // --- divider (9-slice horizontally)
    {
        let (w, h) = (360.0, 24.0);
        let v = vec![
            Part::new(rrect(20.0, 10.0, w - 20.0, 14.0, 2.0), trim).metal().profile(Profile::Cylinder(0.0), 2.0),
            Part::new(Box::new(move |x, y| ((x - 15.0).abs() + (y - 12.0).abs() - 6.5) * 0.7071), lighten(trim, 0.1)).metal().profile(Profile::Bevel, 4.0),
            Part::new(Box::new(move |x, y| ((x - (w - 15.0)).abs() + (y - 12.0).abs() - 6.5) * 0.7071), lighten(trim, 0.1)).metal().profile(Profile::Bevel, 4.0),
        ];
        add("divider", 440, 740, 360, 24, Some([28, 0, 28, 0]), "divider", v, false);
    }
    // --- header ribbon / title plate (9-slice)
    {
        let (w, h) = (380.0, 96.0);
        let v = vec![
            Part::new(poly(vec![[8.0, 30.0], [48.0, 30.0], [48.0, 80.0], [8.0, 80.0], [24.0, 55.0]]), prim.scale(0.55)).profile(Profile::Bevel, 4.0),
            Part::new(poly(vec![[w - 8.0, 30.0], [w - 48.0, 30.0], [w - 48.0, 80.0], [w - 8.0, 80.0], [w - 24.0, 55.0]]), prim.scale(0.55)).profile(Profile::Bevel, 4.0),
            Part::new(rrect(34.0, 14.0, w - 34.0, 72.0, 10.0), prim).profile(Profile::Cylinder(0.0), 29.0).spec(0.5, 24.0),
            Part::new(rrect(34.0, 14.0, w - 34.0, 20.0, 3.0), trim).metal().profile(Profile::Cylinder(0.0), 3.0).deco(),
            Part::new(rrect(34.0, 66.0, w - 34.0, 72.0, 3.0), trim).metal().profile(Profile::Cylinder(0.0), 3.0).deco(),
        ];
        add("header", 0, 780, 380, 96, Some([60, 0, 60, 0]), "header", v, true);
    }
    // render
    let mut img = Canvas::new(aw, ah);
    let mut frames = vec![];
    for (i, it) in items.iter_mut().enumerate() {
        let m = if it.role == "bar_fill" || it.role == "divider" || it.role == "bar" { 0.0 } else { 6.0 };
        let (w, h) = ((it.w as f32 * k).round() as usize, (it.h as f32 * k).round() as usize);
        let st = parts::Style { outline: 2.5 * k, shadow: if it.shadow { 0.4 } else { 0.0 }, shadow_offset: 4.0 * k, shadow_blur: 4.0 * k, rim: 0.3, ..Default::default() };
        let mut ps = std::mem::take(&mut it.parts);
        for p in ps.iter_mut() {
            let sd = std::mem::replace(&mut p.sd, Box::new(|_, _| 0.0));
            // shrink the design into the frame so outline + shadow keep transparent padding
            let fx = (it.w as f32 - 2.0 * m) / it.w as f32;
            let fy = (it.h as f32 - 2.0 * m) / it.h as f32;
            let f = fx.min(fy);
            let ox = (m + it.w as f32 * (fx - f) * 0.5) * k;
            let oy = (m + it.h as f32 * (fy - f) * 0.5) * k;
            p.sd = place(sd, k * f, ox, oy);
            p.bevel *= k * f;
        }
        let c = parts::render(&ps, w, h, &lit, &st, ctx.seed(l.seed, i as u32));
        let (x, y) = ((it.x as f32 * k).round() as usize, (it.y as f32 * k).round() as usize);
        blit(&mut img, &c, x as isize, y as isize);
        let mut f = Frame::new(&it.name, x, y, w, h).role(&it.role);
        if let Some(n) = it.nine {
            let sc = (1.0 - 2.0 * m / it.w.min(it.h) as f32).min(1.0);
            let mm = |v: usize| -> usize { if v == 0 { 0 } else { ((v as f32 * sc + m) * k).round() as usize } };
            f = f.nine([mm(n[0]), mm(n[1]), mm(n[2]), mm(n[3])]);
        }
        frames.push(f);
    }
    let meta = serde_json::json!({"kind": "ui_kit", "scale": k, "nine_slice_order": "left, top, right, bottom (px)", "states": "button_* come in normal / hover / pressed", "bars": "draw bar_frame, then a bar_fill_* clipped/scaled horizontally to the value inside it (14 px inset at scale 1)"});
    Ok(SheetOut { image: img, frames, extras: vec![], meta })
}
