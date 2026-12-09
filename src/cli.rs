//! Command-line interface.

use std::path::PathBuf;

use clap::Parser;

/// Fader — a clean, themeable local music player.
#[derive(Debug, Parser)]
#[command(version, about, long_about = None)]
pub struct Cli {
    /// Files or folders to play right away.
    pub paths: Vec<PathBuf>,

    /// Use this config directory instead of the default (also: $FADER_CONFIG_DIR).
    #[arg(short, long, value_name = "DIR")]
    pub config_dir: Option<PathBuf>,

    /// Print the names of all available themes and exit.
    #[arg(long)]
    pub list_themes: bool,

    /// Print a theme as TOML and exit — a starting point for your own theme.
    #[arg(long, value_name = "NAME")]
    pub dump_theme: Option<String>,

    /// Print the config, themes and cache paths and exit.
    #[arg(long)]
    pub print_paths: bool,

    /// Ignore the library cache and re-read every file's tags.
    #[arg(long)]
    pub rescan: bool,

    /// Graphics backend. Defaults to OpenGL on Linux (most compatible) and
    /// wgpu/Metal on macOS.
    #[arg(long, value_enum, env = "FADER_RENDERER")]
    pub renderer: Option<RendererArg>,

    /// More logging (-v info, -vv debug, -vvv trace). RUST_LOG overrides this.
    #[arg(short, long, action = clap::ArgAction::Count)]
    pub verbose: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum RendererArg {
    /// OpenGL via glow.
    Glow,
    /// wgpu: Metal on macOS, Vulkan (or GL) on Linux.
    Wgpu,
}

impl RendererArg {
    pub fn platform_default() -> Self {
        if cfg!(target_os = "macos") {
            Self::Wgpu
        } else {
            Self::Glow
        }
    }
}

impl From<RendererArg> for eframe::Renderer {
    fn from(r: RendererArg) -> Self {
        match r {
            RendererArg::Glow => Self::Glow,
            RendererArg::Wgpu => Self::Wgpu,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn cli_is_well_formed() {
        Cli::command().debug_assert();
    }

    #[test]
    fn parses_paths_and_flags() {
        let cli = Cli::parse_from([
            "fader",
            "-vv",
            "--dump-theme",
            "Rust Dark",
            "a.flac",
            "music/",
        ]);
        assert_eq!(cli.verbose, 2);
        assert_eq!(cli.dump_theme.as_deref(), Some("Rust Dark"));
        assert_eq!(cli.paths.len(), 2);
    }
}
