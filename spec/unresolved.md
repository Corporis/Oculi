# Unresolved

- **Menu bar icon.** The menu bar wants a one-colour template; the logo is
  colourful. Oculi uses the logo's alpha silhouette, shape unchanged. Needs
  the owner's yes.
- **Enter.** eSearch's Enter is OCR. Until OCR exists Enter copies.
- **Selection across displays.** Each display has its own selection, as in
  eSearch; a selection spanning two displays is not supported.
- **Goldens.** Figma Capture Light/Dark not yet exported to `goldens/`; the
  overlay has no off-screen snapshot yet.
- **Snipaste's own documentation** (docs.snipaste.com) does not resolve from
  this machine. Pin keys follow common Snipaste usage (F3, ⇧F3, 1–4, Space,
  double click, ⌃ wheel); check against a copy of the docs.
- **⌥V** pins the clipboard: F3 alone is often taken by macOS.
- **Signing.** An ad-hoc signature changes with every build, so macOS may ask
  for Screen Recording again after a rebuild. A stable signing identity fixes it.
- **Polyline.** The line tool draws straight lines; corners (`add_corner`) are
  in the model but not bound to a gesture yet.
