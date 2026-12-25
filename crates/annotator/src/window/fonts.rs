//! The fonts for the window and for texts on the picture.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use eframe::egui::{FontData, FontDefinitions, FontFamily};
use egui_system_font_provider::SystemFontProvider;
use epaint::text::FontProvider;

use super::theme::BOLD;

const NORMAL_FILE: &str = "segoeui.ttf";
const BOLD_FILE: &str = "segoeuib.ttf";

/// The window and the saved pictures use the same ones, so that a text looks alike in both.
pub struct FontSet {
    pub definitions: FontDefinitions,
    /// Asked for characters that no other font has.
    pub fallbacks: Vec<Arc<dyn FontProvider>>,
}

impl FontSet {
    /// Segoe UI where it exists, otherwise the fonts that come with the program. The fonts of the system help
    /// out with characters that these do not have.
    pub fn load() -> Self {
        Self { definitions: definitions(), fallbacks: vec![Arc::new(SystemFontProvider::new())] }
    }
}

fn definitions() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let built_in = fonts.families[&FontFamily::Proportional].clone();
    fonts.families.insert(FontFamily::Name(BOLD.into()), built_in);
    if let Some(folder) = font_folder() {
        prefer(&mut fonts, FontFamily::Proportional, &folder.join(NORMAL_FILE));
        prefer(&mut fonts, FontFamily::Name(BOLD.into()), &folder.join(BOLD_FILE));
    }
    fonts
}

fn font_folder() -> Option<PathBuf> {
    let windows = std::env::var_os("SystemRoot")?;
    Some(Path::new(&windows).join("Fonts"))
}

/// Without the file the built-in fonts stay in use, and texts only look different.
fn prefer(fonts: &mut FontDefinitions, family: FontFamily, file: &Path) {
    let Ok(content) = std::fs::read(file) else { return };
    let name = file.display().to_string();
    fonts.font_data.insert(name.clone(), Arc::new(FontData::from_owned(content)));
    fonts.families.entry(family).or_default().insert(0, name);
}
