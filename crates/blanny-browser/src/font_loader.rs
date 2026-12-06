use fontdue::{Font, FontSettings};
use std::env;
use std::error::Error;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const REGULAR_CANDIDATES: &[&str] = &[
    r"C:\Windows\Fonts\segoeui.ttf",
    r"C:\Windows\Fonts\arial.ttf",
    r"C:\Windows\Fonts\calibri.ttf",
    r"C:\Windows\Fonts\tahoma.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
    "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/TTF/DejaVuSans.ttf",
    "/System/Library/Fonts/Supplemental/Arial.ttf",
    "/Library/Fonts/Arial.ttf",
];

const BOLD_CANDIDATES: &[&str] = &[
    r"C:\Windows\Fonts\segoeuib.ttf",
    r"C:\Windows\Fonts\arialbd.ttf",
    r"C:\Windows\Fonts\calibrib.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
    "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
    "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
];

const MONO_CANDIDATES: &[&str] = &[
    r"C:\Windows\Fonts\consola.ttf",
    r"C:\Windows\Fonts\lucon.ttf",
    r"C:\Windows\Fonts\cour.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationMono-Regular.ttf",
    "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
    "/System/Library/Fonts/Menlo.ttc",
];

pub struct LoadedFonts {
    pub regular: Font,
    pub bold: Option<Font>,
    pub mono: Option<Font>,
}

pub fn load_browser_fonts() -> Result<LoadedFonts, Box<dyn Error>> {
    let regular = if let Some(env_path) = env::var_os("BLANNY_FONT") {
        load_font_from_path(&PathBuf::from(env_path))?
    } else {
        find_first_font(REGULAR_CANDIDATES).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "Nessun font di sistema trovato. Imposta BLANNY_FONT al percorso di un file .ttf o .otf.",
            )
        })?
    };

    let bold = find_first_font(BOLD_CANDIDATES);
    let mono = find_first_font(MONO_CANDIDATES);

    Ok(LoadedFonts {
        regular,
        bold,
        mono,
    })
}

fn find_first_font(candidates: &[&str]) -> Option<Font> {
    for candidate in candidates {
        let path = PathBuf::from(candidate);
        if path.is_file()
            && let Ok(font) = load_font_from_path(&path)
        {
            return Some(font);
        }
    }
    None
}

fn load_font_from_path(path: &Path) -> Result<Font, Box<dyn Error>> {
    let data = fs::read(path)?;
    Font::from_bytes(data, FontSettings::default()).map_err(|err| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("Font non valido in '{}': {err:?}", path.display()),
        )
        .into()
    })
}
