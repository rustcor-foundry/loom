use super::*;
use crate::util::color::OPAQUE;

#[test]
fn default_theme_uses_loom_bridge_palette() {
    assert_eq!(ThemeKind::default(), ThemeKind::LoomBridge);
    assert_eq!(ThemeKind::LoomBridge.to_string(), "Loom Bridge");

    let theme = WarpThemeConfig::new().theme(&ThemeKind::LoomBridge);
    assert_eq!(theme.name().as_deref(), Some("Loom Bridge"));
    assert_eq!(
        theme.background(),
        Fill::Solid(ColorU::from_u32(0x0B0F14FF))
    );
    assert_eq!(
        theme.foreground(),
        Fill::Solid(ColorU::from_u32(0xCDD6DFFF))
    );
    assert_eq!(theme.accent(), Fill::Solid(ColorU::from_u32(0x22D3EEFF)));

    let colors = theme.terminal_colors();
    assert_eq!(colors.normal.black, AnsiColor::from_u32(0x0A0F14FF));
    assert_eq!(colors.normal.green, AnsiColor::from_u32(0x22C55EFF));
    assert_eq!(colors.normal.blue, AnsiColor::from_u32(0x38BDF8FF));
    assert_eq!(colors.normal.cyan, AnsiColor::from_u32(0x22D3EEFF));
    assert_eq!(colors.bright.black, AnsiColor::from_u32(0x1F2937FF));
    assert_eq!(colors.bright.white, AnsiColor::from_u32(0xFFFFFFFF));
}

#[test]
fn adeberry_compatibility_slot_uses_loom_classic_palette() {
    assert_eq!(ThemeKind::Adeberry.to_string(), "Loom Classic");

    let theme = WarpThemeConfig::new().theme(&ThemeKind::Adeberry);
    assert_eq!(theme.name().as_deref(), Some("Loom Classic"));
    assert_eq!(
        theme.background(),
        Fill::Solid(ColorU::from_u32(0x07110FFF))
    );
    assert_eq!(
        theme.foreground(),
        Fill::Solid(ColorU::from_u32(0xE8FFF8FF))
    );
    assert_eq!(theme.accent(), Fill::Solid(ColorU::from_u32(0x39FFB6FF)));

    let colors = theme.terminal_colors();
    assert_eq!(colors.normal.red, AnsiColor::from_u32(0xFF5F6DFF));
    assert_eq!(colors.normal.green, AnsiColor::from_u32(0x4DFFB2FF));
    assert_eq!(colors.bright.cyan, AnsiColor::from_u32(0x8CFFF6FF));
}

#[test]
#[cfg(not(target_family = "wasm"))]
fn in_memory_theme_generation_test() {
    let mountains_bg_path: PathBuf = [
        env!("CARGO_MANIFEST_DIR"),
        "assets",
        "async",
        "jpg",
        "mountains.jpg",
    ]
    .iter()
    .collect();

    let mut in_memory_theme = warpui::r#async::block_on(InMemoryThemeOptions::new(
        "mountains".to_string(),
        mountains_bg_path.clone(),
    ))
    .unwrap();

    let mountains_bg_path_string = mountains_bg_path.to_str().unwrap_or_default().to_owned();
    assert_eq!(
        in_memory_theme.theme(),
        WarpTheme::new(
            // the theme defaults to the 0th bg color
            ColorU::new(35, 31, 44, OPAQUE).into(),
            // this background color makes it a "dark" theme, so the foreground is white
            ColorU::white(),
            // the most distinct accent color is 3rd one
            ColorU::new(238, 203, 111, OPAQUE).into(),
            None,
            Some(Details::Darker),
            dark_mode_colors(),
            Some(Image {
                source: AssetSource::LocalFile {
                    path: mountains_bg_path_string.clone(),
                    content_version: None,
                },
                opacity: 30,
            }),
            Some("mountains".to_string()),
        )
    );

    in_memory_theme.chosen_bg_color_index = 2;

    assert_eq!(
        in_memory_theme.theme(),
        WarpTheme::new(
            // now the background is the 2nd one
            ColorU::new(229, 142, 113, OPAQUE).into(),
            // changing the background color made this a light theme
            ColorU::black(),
            // now the 4th color is the most distinct color
            ColorU::new(193, 217, 212, OPAQUE).into(),
            None,
            Some(Details::Lighter),
            light_mode_colors(),
            Some(Image {
                source: AssetSource::LocalFile {
                    path: mountains_bg_path_string,
                    content_version: None,
                },
                opacity: 30,
            }),
            Some("mountains".to_string()),
        )
    );
}
