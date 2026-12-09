//! Fader — a clean, themeable local music player with optional visualizers.
//!
//! Module map (see `docs/ARCHITECTURE.md` for the longer tour):
//!
//! - [`app`]        state, the `Command` enum and its dispatcher, shortcuts
//! - [`ui`]         all drawing, split by screen region
//! - [`audio`]      playback engine (rodio) + sample tap for visualizers
//! - [`visualizer`] FFT analysis and the visualizer painters
//! - [`library`]    tag reading, background scanning, JSON cache
//! - [`queue`]      play order, shuffle, repeat
//! - [`theme`]      palette → egui style, built-in + user TOML themes
//! - [`config`]     `config.toml` and well-known paths

mod app;
mod audio;
mod cli;
mod config;
mod covers;
mod library;
mod media_controls;
mod queue;
mod theme;
mod ui;
mod util;
mod visualizer;

use std::sync::Arc;

use anyhow::anyhow;
use clap::Parser as _;

use crate::{
    cli::Cli,
    config::{APP_ID, APP_NAME, Config, Paths},
    theme::{ThemeOrigin, ThemeRegistry},
};

const ICON_PNG: &[u8] = include_bytes!("../assets/icons/png/fader-256.png");

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    init_logging(cli.verbose);

    let paths = Paths::resolve(cli.config_dir.clone())?;

    if cli.print_paths {
        println!("dir     {}", paths.config_dir.display());
        println!("config  {}", paths.config_file.display());
        println!("themes  {}", paths.themes_dir.display());
        println!("cache   {}", paths.library_cache().display());
        return Ok(());
    }
    if cli.list_themes || cli.dump_theme.is_some() {
        let themes = ThemeRegistry::load(&paths.themes_dir);
        if let Some(name) = &cli.dump_theme {
            let entry = themes
                .get(name)
                .ok_or_else(|| anyhow!("no theme named {name:?}; try --list-themes"))?;
            print!("{}", entry.theme.to_toml());
        } else {
            for e in themes.entries() {
                let origin = match &e.origin {
                    ThemeOrigin::Builtin => "built-in".to_owned(),
                    ThemeOrigin::User(p) => p.display().to_string(),
                };
                println!(
                    "{:<22} {:<6} {origin}",
                    e.theme.name,
                    e.theme.mode.label().to_lowercase()
                );
            }
            for (path, err) in &themes.errors {
                eprintln!("error: {}: {err}", path.display());
            }
        }
        return Ok(());
    }

    if cli.rescan {
        let _ = std::fs::remove_file(paths.library_cache());
    }
    let config = Config::load(&paths.config_file);
    if let Err(e) = &config {
        log::error!("{e:#}");
    }

    let renderer = cli
        .renderer
        .unwrap_or_else(cli::RendererArg::platform_default);
    log::info!("renderer: {renderer:?}");
    let options = eframe::NativeOptions {
        renderer: renderer.into(),
        viewport: egui::ViewportBuilder::default()
            .with_title(APP_NAME)
            .with_app_id(APP_ID)
            .with_inner_size([1240.0, 780.0])
            .with_min_inner_size([760.0, 480.0])
            .with_drag_and_drop(true)
            .with_icon(Arc::new(app_icon())),
        ..Default::default()
    };

    let open = cli.paths;
    eframe::run_native(
        APP_NAME,
        options,
        Box::new(move |cc| Ok(Box::new(app::FaderApp::new(cc, paths, config, open)))),
    )
    .map_err(|e| anyhow!("{e}"))
}

fn init_logging(verbose: u8) {
    let default = match verbose {
        0 => "warn,fader=info",
        1 => "info",
        2 => "info,fader=debug",
        _ => "debug,fader=trace",
    };
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or(default))
        .format_timestamp_millis()
        .init();
}

fn app_icon() -> egui::IconData {
    match image::load_from_memory(ICON_PNG) {
        Ok(img) => {
            let rgba = img.to_rgba8();
            egui::IconData {
                width: rgba.width(),
                height: rgba.height(),
                rgba: rgba.into_raw(),
            }
        }
        Err(e) => {
            log::warn!("bundled icon could not be decoded: {e}");
            egui::IconData::default()
        }
    }
}
