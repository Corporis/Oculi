# Platform matrix

| Spike | macOS 26 (M-series, 1 display, 2×) | Windows | Linux |
|---|---|---|---|
| Freeze all displays (xcap, CGWindowListCreateImage) | 120 ms cold, 22–42 ms warm, 2940×1912 | untested | untested |
| Window list | needs Screen Recording; without it only the menu bar | untested | untested |
| Full-screen overlay above menu bar and Dock | GPUI `WindowKind::PopUp` (NSPanel, level 101), made borderless before it shows: with GPUI's hidden title bar macOS 27.0 puts it 30 pt down, below the menu bar | untested | untested |
| Global shortcut ⌥C | global-hotkey 0.11 | untested | untested |
| PNG on the clipboard | GPUI `ClipboardItem::new_image` | untested | untested |
| Permission | CGPreflight/RequestScreenCaptureAccess | n/a | n/a |
