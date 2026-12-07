"""Prevent KDE-inspired styling updates from touching print/export behavior."""
import pathlib
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[1]


class KDEStyleContract(unittest.TestCase):
    def test_exact_catppuccin_accents_and_dark_light_switch(self):
        text = (ROOT / 'src/theme.rs').read_text()
        self.assertIn('rgb(0x74c7ec)', text)  # Mocha Sapphire
        self.assertIn('rgb(0x209fb5)', text)  # Latte Sapphire
        self.assertIn('pub fn watch_desktop()', text)
        self.assertIn('ctx.set_visuals_of(egui::Theme::Dark', text)
        self.assertIn('ctx.set_visuals_of(egui::Theme::Light', text)

    def test_breeze_like_ui_is_concentrated_in_theme_and_gui(self):
        theme = (ROOT / 'src/theme.rs').read_text()
        gui = (ROOT / 'src/gui.rs').read_text()
        self.assertIn('egui::CornerRadius::same(4)', theme)
        self.assertIn('v.slider_trailing_fill = true;', theme)
        self.assertIn('v.collapsing_header_frame = true;', theme)
        self.assertEqual(gui.count('theme::settings_group(self.active_flavor).show'), 5)
        self.assertIn('theme::toolbar_frame(self.active_flavor)', gui)
        self.assertIn('theme::preview_frame(self.active_flavor)', gui)

    def test_preview_guides_remain_ui_only(self):
        gui = (ROOT / 'src/gui.rs').read_text()
        self.assertIn('self.draw_preview_guides(ui, response.rect)', gui)
        self.assertIn('Preview guides are never printed', gui)
        self.assertIn('self.start_export()', gui)
        self.assertIn('self.start_dialog(DialogKind::AddImages)', gui)


if __name__ == '__main__':
    unittest.main()
