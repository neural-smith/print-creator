# Print Creator — appearance

The desktop and browser UIs are GPUI Kit views (`src/gui.rs`) styled entirely
from GPUI Component theme tokens — no bespoke widget painting, no embedded
palettes in view code.

- **Catppuccin Mocha** (dark) and **Catppuccin Latte** (light) themes,
  vendored from GPUI Kit's `themes/` directory into
  `assets/themes/catppuccin.json` and registered at startup
  (`src/theme.rs::apply_flavor`).
- **Follow desktop / Dark / Light** appearance choice in the header.
  "Follow desktop" resolves against the XDG appearance portal with
  `kdeglobals` as fallback (`theme::watch_desktop`), because some Linux
  compositors don't deliver native theme events to the window reliably.
  Manual choices always win.
- Layout follows the GPUI Kit Design Guides: document-workspace shell
  (toolbar, resizable inspector sidebar, preview workspace, status bar),
  sentence-case copy, one primary action (Export), visible labels and help
  text, designed empty/loading/error states. Colors come from
  `cx.theme()` semantic tokens only.
- Preview guides (paper edge, image frames) are UI-only overlays painted
  from theme `primary`/`warning` tokens; they never reach the rendered
  page, PDF, or page images.
- No change to export, print, PDF, cropping, CLI, metadata, Flatpak,
  AppImage, or the application ID from the appearance layer.
