// Supply a local EPUB. Compare stdout across builds to check pagination and pixels.
use plato_core::document::{epub::EpubDocument, Document, Location};
use std::{hash::Hasher, time::Instant};

fn main() {
    let mut doc = EpubDocument::new(std::env::args_os().nth(1).unwrap()).unwrap();
    doc.enable_layout_cache();
    doc.layout(1072, 1448, 11., 300);
    doc.set_margin_width(8);
    doc.set_line_height(1.2);
    let start = Instant::now();
    let seek = std::env::args()
        .nth(2)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let mut loc = doc.resolve_location(Location::Exact(seek)).unwrap();
    eprintln!("Initial lookup {:?}", start.elapsed());
    let mut pages = vec![];
    loop {
        let now = Instant::now();
        let (page, at) = doc.pixmap(Location::Exact(loc), 1., 1).unwrap();
        assert_eq!(loc, at);
        let mut hash = fxhash::FxHasher::default();
        hash.write(&page.data);
        println!("{} {:x}", loc, hash.finish());
        pages.push(loc);
        if seek > 0 {
            return;
        }
        let lookup = Instant::now();
        let next = doc.resolve_location(Location::Next(loc));
        if pages.len() == 1 {
            eprintln!("Cover neighbor lookup {:?}", lookup.elapsed());
        }
        if pages.len() < 4 {
            eprintln!(
                "Page {} including next lookup {:?}",
                pages.len(),
                now.elapsed()
            );
        }
        let Some(next) = next else { break };
        assert!(next > loc);
        loc = next;
    }
    eprintln!("{} pages in {:?}", pages.len(), start.elapsed());
    for pair in pages.windows(2).rev() {
        assert_eq!(
            doc.resolve_location(Location::Previous(pair[1])),
            Some(pair[0])
        );
    }
}
