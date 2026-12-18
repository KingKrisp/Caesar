// Exercise long single-file EPUBs without checking in any user books.
use plato_core::document::{epub::EpubDocument, Document, Location};
use std::{fs, io::Write, path::Path};
use zip::{write::SimpleFileOptions, ZipWriter};

fn open() -> EpubDocument {
    let mut book = EpubDocument::new("test.epub").unwrap();
    book.enable_layout_cache();
    book.layout(640, 800, 11., 300);
    book
}

#[test]
fn long_section_survives_reverse_turns_reopen_reflow_and_bad_cache() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    let root = std::env::temp_dir().join(format!("caesar-window-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    for dir in ["css", "fonts", "hyphenation-patterns"] {
        std::os::unix::fs::symlink(assets.join(dir), root.join(dir)).unwrap();
    }
    std::env::set_current_dir(&root).unwrap();
    let mut zip = ZipWriter::new(fs::File::create("test.epub").unwrap());
    let mut body = String::from("<html><body><div><p>Title</p></div><div>");
    for n in 0..220 {
        body.push_str(&format!(
            "<p>Section{n} {}</p>",
            "A journey through the mountains. ".repeat(7)
        ));
    }
    body.push_str("</div></body></html>");
    for (path, content) in [
        (
            "META-INF/container.xml",
            r#"<container><rootfile full-path="content.opf"/></container>"#,
        ),
        (
            "content.opf",
            r#"<package><manifest><item id="part" href="part.xhtml"/></manifest><spine><itemref idref="part"/></spine></package>"#,
        ),
        ("part.xhtml", body.as_str()),
    ] {
        zip.start_file(path, SimpleFileOptions::default()).unwrap();
        zip.write_all(content.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
    let mut doc = open();
    let mut pages = vec![];
    let mut loc = doc.resolve_location(Location::Exact(0)).unwrap();
    let mut markers = Vec::new();
    loop {
        pages.push(loc);
        for word in doc.words(Location::Exact(loc)).unwrap().0 {
            if let Some(n) = word.text.strip_prefix("Section") {
                markers.push(n.parse::<usize>().unwrap());
            }
        }
        let Some(next) = doc.resolve_location(Location::Next(loc)) else {
            break;
        };
        assert!(next > loc);
        loc = next;
    }
    assert_eq!(markers, (0..220).collect::<Vec<_>>());
    for pair in pages.windows(2).rev() {
        assert_eq!(
            doc.resolve_location(Location::Previous(pair[1])),
            Some(pair[0])
        );
    }
    let at = pages[pages.len() * 2 / 3];
    let pixels = doc.pixmap(Location::Exact(at), 1., 1).unwrap().0.data;
    drop(doc);
    let cache = fs::read_dir(".layout-cache")
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let mut doc = open();
    assert_eq!(
        pixels,
        doc.pixmap(Location::Exact(at), 1., 1).unwrap().0.data
    );
    doc.layout(800, 640, 13., 300);
    doc.pixmap(Location::Exact(at), 1., 1).unwrap();
    drop(doc);
    assert_eq!(fs::read_dir(".layout-cache").unwrap().count(), 2);
    fs::write(cache, b"invalid").unwrap();
    assert_eq!(
        pixels,
        open().pixmap(Location::Exact(at), 1., 1).unwrap().0.data
    );
    std::env::set_current_dir(assets).unwrap();
    fs::remove_dir_all(root).unwrap();
}
