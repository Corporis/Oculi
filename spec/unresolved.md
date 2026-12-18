# Unresolved

- **Menu bar icon.** The menu bar wants a one-colour template; the logo is
  colourful. Oculi uses the logo's alpha silhouette, shape unchanged. Needs
  the owner's yes.
- **Vertical text.** It is read, but picked as if it ran left to right.
- **Double click in Chinese and Japanese** picks up to the next punctuation
  mark, not a dictionary word.
- **`oar-ocr-core` instead of `oar-ocr`.** GPUI pins `unicode-properties`
  0.1.3 and `oar-ocr` 0.11 wants 0.1.4; look again when GPUI moves.
- **Selection across displays.** Each display has its own selection, as in
  eSearch; a selection spanning two displays is not supported.
- **Goldens.** Figma Capture Light/Dark not yet exported to `goldens/`; the
  overlay has no off-screen snapshot yet.
- **Snipaste's own documentation** (docs.snipaste.com) does not resolve from
  this machine. Pin keys follow common Snipaste usage (1–4, Space,
  double click, ⌃ wheel); check against a copy of the docs.
- **No F keys.** macOS uses F3 for Mission Control, so pins use ⌘P (in the
  capture), ⌥V (clipboard) and ⌥H (hide all) instead of Snipaste's F3 and ⇧F3.
- **Signing.** `bundle.sh` signs with a local certificate ("Oculi Local Signing",
  else Apple Development), so Screen Recording survives rebuilds. Without one the
  signature is ad hoc and macOS asks again after each build. A release needs a Developer ID.
- **Polyline.** The line tool draws straight lines; corners (`add_corner`) are
  in the model but not bound to a gesture yet.
- **Permissions for sources.** A browser's address and a reader's file need
  Automation, which macOS asks for once per app. Oculi asks the apps that are
  running at its first start and whenever Record Where Captures Come From is
  turned on, so the prompt does not come over a capture; an app started later asks at its first capture, and
  that capture goes without its address. Like Screen Recording, the answer
  survives a rebuild only with a stable signature.
- **Sources: decided, on by default** (2026-12-18, the owner, as other apps
  do). Off only when the user turns Record Where Captures Come From off, for
  the pasteboard as for sending.
- **Current page in Preview and Zotero.** Neither tells another app which page
  is open; only Skim does. Cerebri finds the page from the text instead.
