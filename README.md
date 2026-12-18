# Caesar

An offline fork of [Plato](https://github.com/baskerville/plato) for Kobo e-readers, developed on the Clara HD.

| Library | Reading controls | Settings |
| :---: | :---: | :---: |
| ![Library sorted by date opened](artworks/caesar-library.png) | ![In-book controls](artworks/caesar-reader.png) | ![Settings](artworks/caesar-settings.png) |

## Changes from Plato

- Sort by **Date Opened** to keep recent books at the top. Series and book numbers appear beside the author.
- Tap the center of a book to change its layout, search or jump to a page.
- Customize taps, holds, swipes and shortcuts in **Settings → Controls**.
- Set the Kobo clock in **Settings → System → Set time**. Enter four digits in 24-hour time.
- **System info** shows battery time from the hardware gauge or measured drain. Without a gauge, Caesar needs at least five minutes and a two-point drop in charge. Dark bars show used storage and RAM.
- The default sleep, power-off and USB sharing screens use matching icons and typography.
- Edit frontlight presets, typography and touch zones on the reader.
- Write Markdown notes, manage screenshots and use a scientific calculator.
- Read offline with no Wi-Fi controls, background fetchers or external link queue.

Caesar paginates long EPUB sections incrementally. After two turns in the same direction, it prepares an extra page ahead when the page is small enough.

## E Ink refresh

In **Settings → Display**, enter a full refresh interval for normal and dark mode. Choose 1–255 pages, or 0 to disable scheduled full refreshes.

**Adaptive refresh** is off by default. Turn it on to refresh sooner on pages with heavy ink coverage or lots of gray. The interval you entered remains the upper limit. Zero still disables scheduled refreshes.

## Installation

Read the [installation notes](doc/INSTALL_HANDOFF.md) and [recovery guide](doc/RECOVERY.md) before changing your Kobo. Back up the device and keep stock Plato available. The launcher still uses the name `plato`.

The original installation was tested on a Clara HD (376) running firmware 4.8.10959. The latest interface, caching and refresh changes have only been tested in simulation.

[Build](doc/BUILD.md) · [Plato guide](doc/GUIDE.md) · [Manual](doc/MANUAL.md) · [AGPL v3](LICENSE-AGPLv3)

Based on the work of [baskerville and Plato contributors](https://github.com/baskerville/plato). [Support the original author](https://www.paypal.com/cgi-bin/webscr?cmd=_s-xclick&hosted_button_id=KNAR2VKYRYUV6)

The interface uses [Nunito](crates/core/src/font/nunito/OFL.txt). Change it under **Settings → Display → System font**. Book fonts are set separately under **Reading**.
