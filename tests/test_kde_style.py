"""Catppuccin appearance contract for the GPUI Kit UI.

The egui-era egui::Visuals wiring is gone; the contract now is that the
flavor choice (Catppuccin Mocha/Latte + desktop following) lives in
theme.rs, the vendored Catppuccin themes carry the Sapphire accents, and
the view consumes semantic theme tokens instead of embedding palettes.
"""
import pathlib
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[1]


class KDEStyleContract(unittest.TestCase):
    def test_catppuccin_themes_and_desktop_following(self):
        text = (ROOT / 'src/theme.rs').read_text()
        self.assertIn('pub const THEME_MOCHA: &str = "Catppuccin Mocha";', text)
        self.assertIn('pub const THEME_LATTE: &str = "Catppuccin Latte";', text)
        self.assertIn('assets/themes/catppuccin.json', text)
        self.assertIn('pub fn watch_desktop()', text)
        self.assertIn('pub fn apply_flavor', text)
        themes = (ROOT / 'assets/themes/catppuccin.json').read_text()
        self.assertIn('#74c7ec', themes.lower())  # Mocha Sapphire accent
        self.assertIn('#209fb5', themes.lower())  # Latte Sapphire accent

    def test_ui_uses_theme_tokens_not_embedded_palettes(self):
        gui = (ROOT / 'src/gui/mod.rs').read_text() + (ROOT / 'src/gui/view.rs').read_text()
        theme = (ROOT / 'src/theme.rs').read_text()
        self.assertIn('cx.theme().muted_foreground', gui)
        self.assertIn('cx.theme().primary', gui)
        self.assertIn('cx.theme().warning', gui)
        self.assertNotIn('egui::', gui)
        self.assertNotIn('eframe', gui)
        self.assertNotIn('egui::', theme)
        cargo = (ROOT / 'Cargo.toml').read_text()
        self.assertNotIn('eframe', cargo)

    def test_preview_guides_remain_ui_only(self):
        gui = (ROOT / 'src/gui/mod.rs').read_text() + (ROOT / 'src/gui/view.rs').read_text()
        self.assertIn('paint_preview_guides', gui)
        self.assertIn("Guides aren't printed", gui)
        self.assertIn('this.start_export(window, cx)', gui)
        self.assertIn('DialogKind::AddImages', gui)
        render = (ROOT / 'src/render.rs').read_text()
        self.assertNotIn('paint_preview_guides', render)


if __name__ == '__main__':
    unittest.main()
