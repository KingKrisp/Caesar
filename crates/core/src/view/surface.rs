// Shared reader and settings geometry. The visible inset is independent of
// the touch target, which fills its entire cell.
use crate::color::{BLACK, GRAY04, GRAY14, WHITE};
use crate::device::CURRENT_DEVICE;
use crate::font::{font_from_style, Fonts, MD_KIND, NORMAL_STYLE};
use crate::framebuffer::Framebuffer;
use crate::geom::{CornerSpec, Rectangle};
use crate::unit::scale_by_dpi;

pub fn card(fb: &mut dyn Framebuffer, r: Rectangle, active: bool) -> Rectangle {
    fb.draw_rectangle(&r, WHITE);
    let gap = (r.height() as i32 / 15).max(2);
    let bounds = rect![r.min.x + gap, r.min.y + gap, r.max.x - gap, r.max.y - gap];
    let radius = (bounds.height() as i32 / 4).min(bounds.width() as i32 / 3);
    fb.draw_rounded_rectangle(
        &bounds,
        &CornerSpec::Uniform(radius),
        if active { BLACK } else { GRAY14 },
    );
    bounds
}

pub fn tile(
    fb: &mut dyn Framebuffer,
    fonts: &mut Fonts,
    r: Rectangle,
    caption: &str,
    value: &str,
    active: bool,
) {
    let bounds = card(fb, r, active);
    let dpi = CURRENT_DEVICE.dpi;
    let w = bounds.width() as i32 - scale_by_dpi(32., dpi) as i32;
    let center = bounds.center();
    let dy = bounds.height() as i32 / 5;
    let mut small = NORMAL_STYLE;
    small.size = 400;
    let mut large = MD_KIND;
    large.size = 550;
    for (style, y, text, color) in [
        (small, center.y - dy, caption, GRAY04),
        (large, center.y + dy, value, BLACK),
    ] {
        let font = font_from_style(fonts, &style, dpi);
        let plan = font.plan(text, Some(w.max(1)), None);
        font.render(
            fb,
            if active { WHITE } else { color },
            &plan,
            pt!(center.x - plan.width / 2, y + font.x_heights.1 as i32 / 2),
        );
    }
}
