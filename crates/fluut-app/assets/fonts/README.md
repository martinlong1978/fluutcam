# Bundled UI fonts

`NotoSans-Regular.ttf` is Noto Sans Regular (unhinted TTF) from the Noto project,
<https://github.com/notofonts/latin-greek-cyrillic>, as published in
<https://github.com/notofonts/notofonts.github.io> (`fonts/NotoSans/unhinted/ttf/`).

It is licensed under the SIL Open Font License, Version 1.1; the licence text is in
[`OFL.txt`](OFL.txt). FluutCAM embeds the file unchanged in the `fluutcam` binary
(D13 §6, spec 08 §8.9). `egui`'s `default_fonts` are off.

`Hack-Regular.ttf` is Hack Regular 3.003 from the Hack project, <https://github.com/source-foundry/Hack>,
the copy that `egui` ships in its `epaint_default_fonts` crate (version 0.36.2, `fonts/`). It is
the monospace font, used where text must line up, such as the crash report (issue #67). Hack is
licensed under the MIT License, and the Bitstream Vera Sans Mono glyphs it is based on under the
Bitstream Vera License; both texts are in [`Hack-LICENSE.txt`](Hack-LICENSE.txt). FluutCAM embeds
the file unchanged. These two are the only fonts the UI loads.
