mod app;
mod decoder;
mod export;
mod histogram;
mod icons;
mod import;
mod library;
mod photo_shader;
mod settings;
mod theme;
mod xmp;

use std::path::PathBuf;

use app::OmaphotosApp;

fn main() -> iced::Result {
    let initial_path = std::env::args_os().nth(1).map(PathBuf::from);
    let fonts = theme::system_fonts();

    iced::application(
        move || OmaphotosApp::boot(initial_path.clone()),
        OmaphotosApp::update,
        OmaphotosApp::view,
    )
    .title(OmaphotosApp::title)
    .theme(OmaphotosApp::theme)
    .subscription(OmaphotosApp::subscription)
    .default_font(fonts.ui)
    .window_size((1360.0, 860.0))
    .antialiasing(true)
    .run()
}
