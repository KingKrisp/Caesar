// Run from the workspace root. Times text rasterization, excluding layout and display updates.
use plato_core::{font::Fonts, framebuffer::Pixmap, geom::Point, color::BLACK};
use std::time::Instant;

fn main() {
    let mut fonts = Fonts::load().unwrap();
    let font = &mut fonts.serif.regular;
    font.set_size(640, 300);
    let plans: Vec<_> = ["A quiet morning by the lake. Bright stars", "faded above the pines as we walked on.", "The boat rocked gently in the shallows.", "“Let’s go!” she called. 0123456789"].iter().map(|s|font.plan(s,None,None)).collect();
    let mut page = Pixmap::new(1072,1448,1);
    let mut times = Vec::new();
    for _ in 0..101 {
        page.data.fill(255);
        let start = Instant::now();
        for i in 0..26 {
            font.render(&mut page, BLACK, &plans[i%4], Point::new(52, 65+i as i32*53));
        }
        times.push(start.elapsed());
        std::hint::black_box(&page);
    }
    times.sort();
    println!("Median {:?}, p90 {:?}", times[50], times[90]);
    if let Some(path) = std::env::var_os("BENCH_PAGE") { std::fs::write(path,page.data).unwrap(); }
}
