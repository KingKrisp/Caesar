# Caesar

**An offline fork of [Plato](https://github.com/baskerville/plato) for Kobo e-readers.** Built around the Clara HD, Caesar lets you change how you turn pages, take Markdown notes and manage screenshots directly on the reader.

[Installation notes](doc/INSTALL_HANDOFF.md) · [Recovery](doc/RECOVERY.md) · [Build from source](doc/BUILD.md) · [Upstream Plato](https://github.com/baskerville/plato)

| Reading controls | Display | Scientific calculator |
| :---: | :---: | :---: |
| [![Nine customizable tap zones](artworks/caesar-tap-bindings.png)](artworks/caesar-tap-bindings.png) | [![Separate refresh intervals for light and dark modes](artworks/caesar-settings.png)](artworks/caesar-settings.png) | [![Calculator with expression history and scientific keypad](artworks/caesar-calculator.png)](artworks/caesar-calculator.png) |

*Clara HD simulator views from the UI tests. Select a screen to see it at full resolution.*

## What Caesar adds

- **Make the controls yours.** Map taps, swipes, holds and drawn gestures to actions. Keep the right edge for page turns and use a corner to open Notes.
- **Set up the screen on the Kobo.** Edit frontlight presets, choose a system font and set separate refresh intervals for normal and dark mode.
- **Keep notes and captures together on the device.** Write Markdown in Notes, browse screenshots in Gallery and rename or delete files without connecting a computer.
- **Organize the library.** Limit the shelf to the Books folder and sort series numerically so volume 10 follows volume 9.
- **Do the math.** Use the scientific keypad, switch between degrees and radians and reuse the previous answer with Ans.
- **Stay offline.** Caesar leaves out Wi-Fi controls, automatic reconnection, background fetchers and external-link queues.

## Under the hood

Caesar lays out long EPUB sections in chunks and saves checkpoints so it can resume layout partway through a section. A background worker prepares neighboring pages, prioritizing the latest position when you turn several pages quickly. The library skips redundant scans, and the gesture handler waits for input between gestures.

## Reading with Plato

Caesar inherits Plato’s bookmarks, highlights, annotations, dictionary lookup, margin cropping, contrast controls and continuous fit-to-width reading.

| Formats | Renderer |
| --- | --- |
| EPUB | Plato’s built-in renderer |
| PDF, CBZ, FB2, MOBI, XPS, TXT | [MuPDF](https://mupdf.com/) |
| DjVu | [DjVuLibre](https://djvu.sourceforge.net/) |

## Before installing

The [installation notes](doc/INSTALL_HANDOFF.md) document a **Kobo Clara HD (376)** on firmware **4.8.10959**. Other devices supported by Plato may work, but Caesar’s changes have not been verified across that range.

Back up your reader first. The [optional recovery launcher](doc/RECOVERY.md) lets you try Caesar for one boot and fall back to stock Plato if startup fails. Keep the stock executable available. The directory and launcher still use the name `plato` for compatibility.

The [guide](doc/GUIDE.md) and [manual](doc/MANUAL.md) cover the underlying Plato reader. Some menus and network features differ in Caesar.

## Credits

Caesar builds on [Plato](https://github.com/baskerville/plato) by baskerville and contributors. [Support the original Plato author](https://www.paypal.com/cgi-bin/webscr?cmd=_s-xclick&hosted_button_id=KNAR2VKYRYUV6) · [AGPL v3](LICENSE-AGPLv3)
