//! Sprite sheets / atlases: layers that render a fixed-size atlas of named frames (tiles, icons, UI
//! parts) with metadata (rects, 9-slice margins, tile size) for game engines.

use crate::canvas::Canvas;
use crate::layers2d::Ctx;
use crate::scene::LayerKind;
use serde::Serialize;
use serde_json::Value;

#[derive(Clone, Debug, Serialize)]
pub struct Frame {
    pub name: String,
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
    /// 9-slice margins [left, top, right, bottom] in pixels
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nine_slice: Option<[usize; 4]>,
    /// what the frame is for (autotile role, state, kind)
    #[serde(skip_serializing_if = "String::is_empty")]
    pub role: String,
    /// frames that should tile seamlessly with themselves / their set
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub seamless: bool,
}

impl Frame {
    pub fn new(name: &str, x: usize, y: usize, w: usize, h: usize) -> Frame {
        Frame { name: name.into(), x, y, w, h, nine_slice: None, role: String::new(), seamless: false }
    }
    pub fn role(mut self, r: &str) -> Frame {
        self.role = r.into();
        self
    }
    pub fn seamless(mut self) -> Frame {
        self.seamless = true;
        self
    }
    pub fn nine(mut self, m: [usize; 4]) -> Frame {
        self.nine_slice = Some(m);
        self
    }
}

pub struct SheetOut {
    pub image: Canvas,
    pub frames: Vec<Frame>,
    /// extra named images (e.g. a level preview built from the tiles)
    pub extras: Vec<(String, Canvas, bool)>,
    pub meta: Value,
}

pub fn is_sheet(k: &LayerKind) -> bool {
    matches!(k, LayerKind::TerrainTiles(_) | LayerKind::TopdownTiles(_) | LayerKind::Icons(_) | LayerKind::UiKit(_))
}

/// Pixel-exact atlas size of a sheet layer (overrides --size: tiles must stay exact).
pub fn natural_size(k: &LayerKind) -> Option<(usize, usize)> {
    match k {
        LayerKind::TerrainTiles(l) => Some(super::terrain::atlas_size(l)),
        LayerKind::TopdownTiles(l) => Some(super::topdown::atlas_size(l)),
        LayerKind::Icons(l) => Some(super::icons::atlas_size(l)),
        LayerKind::UiKit(l) => Some(super::ui::atlas_size(l)),
        _ => None,
    }
}

pub fn render(k: &LayerKind, ctx: &Ctx) -> Result<SheetOut, String> {
    match k {
        LayerKind::TerrainTiles(l) => super::terrain::render(l, ctx),
        LayerKind::TopdownTiles(l) => super::topdown::render(l, ctx),
        LayerKind::Icons(l) => super::icons::render(l, ctx),
        LayerKind::UiKit(l) => super::ui::render(l, ctx),
        _ => Err("not a sheet layer".into()),
    }
}

/// Copy `src` into `dst` at (x, y) (premultiplied, normal over).
pub fn blit(dst: &mut Canvas, src: &Canvas, x: isize, y: isize) {
    for sy in 0..src.h {
        let dy = y + sy as isize;
        if dy < 0 || dy >= dst.h as isize {
            continue;
        }
        for sx in 0..src.w {
            let dx = x + sx as isize;
            if dx < 0 || dx >= dst.w as isize {
                continue;
            }
            let i = dy as usize * dst.w + dx as usize;
            dst.px[i] = crate::canvas::over(dst.px[i], src.px[sy * src.w + sx]);
        }
    }
}

pub fn crop_px(c: &Canvas, x: usize, y: usize, w: usize, h: usize) -> Canvas {
    let mut o = Canvas::new(w, h);
    for yy in 0..h {
        for xx in 0..w {
            if x + xx < c.w && y + yy < c.h {
                o.px[yy * w + xx] = c.px[(y + yy) * c.w + x + xx];
            }
        }
    }
    o
}
