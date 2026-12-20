//! razerctl: one-shot commands for testing and scripting.

use anyhow::{Context, Result, bail};
use clap::{Args, Parser, Subcommand, ValueEnum};
use razer_core::config::{self, Config};
use razer_core::device::{self, Model};
use razer_core::{Device, DpiStages, Effect, HidApi, Rgb, WaveDirection, layout};
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "razerctl",
    version,
    about = "Control a Razer Huntsman Elite, Viper Ultimate and Mouse Dock without Synapse"
)]
struct Cli {
    /// Show protocol traffic (-v debug, -vv every report)
    #[arg(short, long, action = clap::ArgAction::Count, global = true)]
    verbose: u8,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// List supported devices that are plugged in, with their HID interfaces
    List,
    /// Firmware, serial and current settings of every connected device
    Info,
    /// Print the key names usable in custom lighting
    Keys,
    /// Keyboard settings
    #[command(subcommand)]
    Keyboard(KeyboardCmd),
    /// Mouse settings
    #[command(subcommand)]
    Mouse(MouseCmd),
    /// Dock settings
    #[command(subcommand)]
    Dock(DockCmd),
    /// Apply a profile from the config file
    Apply {
        /// Profile name (default: active_profile from the config)
        profile: Option<String>,
        #[arg(long)]
        config: Option<PathBuf>,
    },
    /// Config file helpers
    #[command(subcommand)]
    Config(ConfigCmd),
}

#[derive(Subcommand)]
enum ConfigCmd {
    /// Print where the config file lives
    Path,
    /// Write the example config to the default location (will not overwrite)
    Init,
    /// Check a config file for mistakes
    Check {
        #[arg(long)]
        config: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum KeyboardCmd {
    /// Set a lighting effect
    #[command(subcommand)]
    Effect(EffectCmd),
    /// Get or set brightness (percent)
    Brightness { percent: Option<u8> },
    /// Get or set game mode (disables the Windows key)
    GameMode { state: Option<OnOff> },
    /// Light a single LED to find its position: everything else goes dark
    Probe {
        row: usize,
        col: usize,
        #[arg(default_value = "white")]
        color: Rgb,
    },
    /// Light one key by name, the rest in a dim colour
    Key {
        name: String,
        #[arg(default_value = "white")]
        color: Rgb,
    },
    /// Interactive test: tries each way of sending a whole-keyboard colour and asks what you see
    Diagnose,
}

#[derive(Subcommand)]
enum MouseCmd {
    /// Set a lighting effect (off, static, breathing, spectrum, reactive)
    #[command(subcommand)]
    Effect(EffectCmd),
    /// Get or set brightness (percent)
    Brightness { percent: Option<u8> },
    /// Get or set the current DPI: `dpi 1600` or `dpi 1600 1200`
    Dpi { x: Option<u16>, y: Option<u16> },
    /// Get or set DPI stages: `stages 800 1600 3200 --active 2` (a stage can be `1600x1200`)
    Stages {
        values: Vec<String>,
        /// Active stage, 1-based
        #[arg(long, default_value_t = 1)]
        active: u8,
    },
    /// Get or set polling rate (125, 500, 1000)
    Poll { hz: Option<u16> },
    /// Battery level and charging state
    Battery,
    /// Get or set the sleep timer in seconds (60-900)
    Sleep { seconds: Option<u16> },
    /// Get or set the low-battery warning in percent (5-25)
    LowBattery { percent: Option<u8> },
    /// Dock LED while charging: a colour, or `default` for the animation
    ChargeColor { color: String },
    /// Use a different LED id for lighting commands (debugging aid)
    #[command(hide = true)]
    Led { id: u8 },
}

#[derive(Subcommand)]
enum DockCmd {
    /// Set a lighting effect (off, static, breathing, spectrum)
    #[command(subcommand)]
    Effect(EffectCmd),
    /// Set brightness (percent)
    Brightness { percent: u8 },
}

#[derive(Subcommand, Clone)]
enum EffectCmd {
    Off,
    Static {
        color: Rgb,
    },
    /// No colour = random, one or two colours
    Breathing {
        colors: Vec<Rgb>,
    },
    Spectrum,
    Wave {
        #[arg(value_enum, default_value_t = Dir::Ltr)]
        direction: Dir,
    },
    Reactive {
        color: Rgb,
        #[arg(long, default_value_t = 2)]
        speed: u8,
    },
    Starlight {
        colors: Vec<Rgb>,
        #[arg(long, default_value_t = 2)]
        speed: u8,
    },
    /// Per-key colours: `custom --base 202020 --underglow off --key wasd=red --key esc=blue`
    Custom(CustomArgs),
}

#[derive(Args, Clone)]
struct CustomArgs {
    #[arg(long, default_value = "white")]
    base: Rgb,
    #[arg(long)]
    underglow: Option<Rgb>,
    /// name=colour, repeatable
    #[arg(long = "key")]
    keys: Vec<String>,
}

#[derive(ValueEnum, Clone, Copy)]
enum Dir {
    Ltr,
    Rtl,
}

#[derive(ValueEnum, Clone, Copy)]
enum OnOff {
    On,
    Off,
}

impl EffectCmd {
    fn to_effect(&self) -> Result<Effect> {
        Ok(match self.clone() {
            EffectCmd::Off => Effect::Off,
            EffectCmd::Static { color } => Effect::Static { color },
            EffectCmd::Breathing { colors } => Effect::Breathing { colors },
            EffectCmd::Spectrum => Effect::Spectrum,
            EffectCmd::Wave { direction } => Effect::Wave {
                direction: match direction {
                    Dir::Ltr => WaveDirection::LeftToRight,
                    Dir::Rtl => WaveDirection::RightToLeft,
                },
            },
            EffectCmd::Reactive { color, speed } => Effect::Reactive { color, speed },
            EffectCmd::Starlight { colors, speed } => Effect::Starlight { colors, speed },
            EffectCmd::Custom(a) => {
                let mut keys = std::collections::BTreeMap::new();
                for k in a.keys {
                    let (name, col) = k.split_once('=').context("--key expects name=colour")?;
                    keys.insert(
                        name.to_string(),
                        col.parse::<Rgb>().map_err(anyhow::Error::msg)?,
                    );
                }
                Effect::Custom {
                    base: a.base,
                    underglow: a.underglow,
                    keys,
                }
            }
        })
    }
}

fn main() {
    let cli = Cli::parse();
    let level = match cli.verbose {
        0 => "warn",
        1 => "debug",
        _ => "trace",
    };
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or(level))
        .format_timestamp(None)
        .init();
    if let Err(e) = run(cli.cmd) {
        eprintln!("error: {e:#}");
        std::process::exit(1);
    }
}

fn api() -> Result<HidApi> {
    HidApi::new().context("cannot initialise HID access")
}

/// Open the mouse, preferring the cable connection over the dongle.
fn open_mouse(api: &mut HidApi) -> Result<Device> {
    device::open(api, Model::ViperUltimateWired)
        .or_else(|_| device::open(api, Model::ViperUltimateWireless))
        .context("Viper Ultimate not found (neither wired nor through the dongle)")
}

fn open(api: &mut HidApi, model: Model) -> Result<Device> {
    Ok(device::open(api, model)?)
}

fn run(cmd: Cmd) -> Result<()> {
    match cmd {
        Cmd::List => {
            let mut api = api()?;
            let found = device::enumerate(&mut api)?;
            if found.is_empty() {
                println!("No supported devices found.");
            }
            for c in found {
                println!(
                    "{:<34} interface {:>2}  usage {:#06x}/{:#06x}",
                    c.model.name(),
                    c.interface,
                    c.usage_page,
                    c.usage
                );
            }
        }
        Cmd::Info => info()?,
        Cmd::Keys => {
            let mut row = usize::MAX;
            for &(name, r, c) in layout::KEYS {
                if r as usize != row {
                    row = r as usize;
                    print!("\nrow {row}:");
                }
                print!(" {name}({c})");
            }
            println!("\n\nGroups: wasd, arrows, fkeys, numbers, numpad, media");
            println!("Any LED can also be named r<row>c<col>; rows 6-8 are the underglow.");
        }
        Cmd::Keyboard(k) => keyboard(k)?,
        Cmd::Mouse(m) => mouse(m)?,
        Cmd::Dock(d) => {
            let mut api = api()?;
            let mut dev = open(&mut api, Model::MouseDock)?;
            match d {
                DockCmd::Effect(e) => dev.set_effect(&e.to_effect()?)?,
                DockCmd::Brightness { percent } => dev.set_brightness(percent)?,
            }
        }
        Cmd::Apply { profile, config } => {
            let path = config_path(config)?;
            let cfg = Config::load(&path).map_err(anyhow::Error::msg)?;
            let name = profile.unwrap_or_else(|| cfg.active_profile.clone());
            let p = cfg
                .profile(&name)
                .with_context(|| format!("no profile named '{name}'"))?;
            let mut api = api()?;
            let outcomes = config::apply_profile(&mut api, p, None);
            if outcomes.is_empty() {
                println!("Nothing to apply (no matching devices connected).");
            }
            let mut failed = false;
            for o in outcomes {
                match o.result {
                    Ok(()) => println!("ok    {:<32} {}", o.model.name(), o.setting),
                    Err(e) => {
                        failed = true;
                        println!("FAIL  {:<32} {}: {e}", o.model.name(), o.setting)
                    }
                }
            }
            if failed {
                bail!("some settings could not be applied");
            }
        }
        Cmd::Config(c) => match c {
            ConfigCmd::Path => println!("{}", config_path(None)?.display()),
            ConfigCmd::Init => {
                let path = config_path(None)?;
                if path.exists() {
                    bail!("{} already exists", path.display());
                }
                std::fs::create_dir_all(path.parent().unwrap())?;
                std::fs::write(&path, config::EXAMPLE)?;
                println!("Wrote {}", path.display());
            }
            ConfigCmd::Check { config } => {
                let path = config_path(config)?;
                Config::load(&path).map_err(anyhow::Error::msg)?;
                println!("{} is valid.", path.display());
            }
        },
    }
    Ok(())
}

fn config_path(explicit: Option<PathBuf>) -> Result<PathBuf> {
    explicit
        .or_else(config::default_path)
        .context("cannot work out the config location")
}

fn show<T: std::fmt::Display>(label: &str, r: razer_core::Result<T>) {
    match r {
        Ok(v) => println!("  {label:<20} {v}"),
        Err(e) => println!("  {label:<20} ({e})"),
    }
}

fn info() -> Result<()> {
    let mut api = api()?;
    let models = device::connected_models(&mut api)?;
    if models.is_empty() {
        println!("No supported devices found.");
    }
    for model in models {
        println!("{}", model.name());
        let mut d = match device::open(&mut api, model) {
            Ok(d) => d,
            Err(e) => {
                println!("  cannot talk to it: {e}");
                continue;
            }
        };
        show("firmware", d.firmware());
        show("serial", d.serial());
        show(
            "device mode",
            d.device_mode().map(|m| match m {
                0x00 => "normal".to_string(),
                0x03 => "driver (software only)".to_string(),
                other => format!("{other:#04x}"),
            }),
        );
        match model.kind() {
            razer_core::Kind::Keyboard => {
                show("brightness %", d.brightness());
                show("game mode", d.game_mode().map(on_off));
            }
            razer_core::Kind::Mouse => {
                show("brightness %", d.brightness());
                show("dpi", d.dpi().map(|(x, y)| format!("{x} x {y}")));
                show("dpi stages", d.dpi_stages().map(|s| fmt_stages(&s)));
                show("polling rate Hz", d.polling_rate());
                show(
                    "battery",
                    d.battery().map(|b| {
                        format!(
                            "{}%{}",
                            b.percent,
                            if b.charging { ", charging" } else { "" }
                        )
                    }),
                );
                show("sleep after s", d.idle_time());
                show("low battery %", d.low_battery_threshold());
            }
            razer_core::Kind::Dock => {}
        }
    }
    Ok(())
}

fn on_off(b: bool) -> &'static str {
    if b { "on" } else { "off" }
}

fn fmt_stages(s: &DpiStages) -> String {
    let list: Vec<String> = s
        .stages
        .iter()
        .enumerate()
        .map(|(i, (x, y))| {
            let v = if x == y {
                x.to_string()
            } else {
                format!("{x}x{y}")
            };
            if i + 1 == s.active as usize {
                format!("[{v}]")
            } else {
                v
            }
        })
        .collect();
    list.join(" ")
}

fn keyboard(cmd: KeyboardCmd) -> Result<()> {
    let mut api = api()?;
    if let KeyboardCmd::Diagnose = cmd {
        return diagnose_keyboard(&mut api);
    }
    let mut kb = open(&mut api, Model::HuntsmanElite)?;
    match cmd {
        KeyboardCmd::Effect(e) => kb.set_effect(&e.to_effect()?)?,
        KeyboardCmd::Brightness { percent: None } => println!("{}%", kb.brightness()?),
        KeyboardCmd::Brightness { percent: Some(p) } => kb.set_brightness(p)?,
        KeyboardCmd::GameMode { state: None } => println!("{}", on_off(kb.game_mode()?)),
        KeyboardCmd::GameMode { state: Some(s) } => kb.set_game_mode(matches!(s, OnOff::On))?,
        KeyboardCmd::Probe { row, col, color } => {
            if row >= layout::ROWS || col >= layout::COLS {
                bail!(
                    "row must be 0-{} and col 0-{}",
                    layout::ROWS - 1,
                    layout::COLS - 1
                );
            }
            let mut frame = vec![vec![Rgb::BLACK; layout::COLS]; layout::ROWS];
            frame[row][col] = color;
            kb.set_custom_frame(&frame)?;
            let named = layout::KEYS
                .iter()
                .find(|&&(_, r, c)| r as usize == row && c as usize == col);
            match named {
                Some((n, _, _)) => println!("r{row}c{col} is mapped as '{n}'"),
                None => println!("r{row}c{col} has no name in the layout table"),
            }
        }
        KeyboardCmd::Diagnose => unreachable!(),
        KeyboardCmd::Key { name, color } => {
            let mut keys = std::collections::BTreeMap::new();
            keys.insert(name, color);
            kb.set_effect(&Effect::Custom {
                base: Rgb::new(10, 10, 10),
                underglow: Some(Rgb::BLACK),
                keys,
            })?;
        }
    }
    Ok(())
}

fn ask(prompt: &str) -> String {
    use std::io::Write;
    print!("{prompt}");
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    let _ = std::io::stdin().read_line(&mut line);
    line.trim().to_string()
}

fn describe(r: razer_core::Result<razer_core::report::Report>) -> String {
    match r {
        Ok(resp) => format!("accepted (status {:?})", resp.status()),
        Err(e) => format!("error: {e}"),
    }
}

/// Try every plausible variant of "make the whole keyboard one colour" on every
/// interface that answers, and record what the user sees.
fn diagnose_keyboard(api: &mut HidApi) -> Result<()> {
    use razer_core::commands::{self as cmd, led};
    use razer_core::report::{store, tid};

    println!("Keyboard lighting diagnosis.");
    println!(
        "Quit razerless and the settings window first, so nothing else talks to the keyboard.\n"
    );
    let candidates: Vec<_> = device::enumerate(api)?
        .into_iter()
        .filter(|c| c.model == Model::HuntsmanElite)
        .collect();
    if candidates.is_empty() {
        bail!("Huntsman Elite not found");
    }

    let mut log = Vec::new();
    for c in &candidates {
        let label = format!(
            "interface {} usage {:#06x}/{:#06x}",
            c.interface, c.usage_page, c.usage
        );
        let mut d = match device::open_candidate(api, c) {
            Ok(d) => d,
            Err(e) => {
                println!("{label}: cannot open ({e})");
                continue;
            }
        };
        match d.firmware() {
            Ok(fw) => println!("{label}: answers, firmware {fw}"),
            Err(e) => {
                println!("{label}: does not answer ({e})");
                continue;
            }
        }
        println!(
            "  device mode before: {}",
            d.device_mode()
                .map(|m| format!("{m:#04x}"))
                .unwrap_or_else(|e| e.to_string())
        );
        println!(
            "  reset to normal mode: {}",
            describe(d.send_raw(cmd::set_device_mode(0x00)))
        );
        println!(
            "  device mode after:  {}",
            d.device_mode()
                .map(|m| format!("{m:#04x}"))
                .unwrap_or_else(|e| e.to_string())
        );
        println!(
            "  brightness: {}",
            d.brightness()
                .map(|b| format!("{b}%"))
                .unwrap_or_else(|e| e.to_string())
        );

        let variants: [(&str, &str, Rgb, u8, u8, u8); 6] = [
            (
                "A",
                "red",
                Rgb::new(255, 0, 0),
                store::VARSTORE,
                led::BACKLIGHT,
                tid::EXTENDED,
            ),
            (
                "B",
                "green",
                Rgb::new(0, 255, 0),
                store::NOSTORE,
                led::BACKLIGHT,
                tid::EXTENDED,
            ),
            (
                "C",
                "blue",
                Rgb::new(0, 0, 255),
                store::VARSTORE,
                led::ZERO,
                tid::EXTENDED,
            ),
            (
                "D",
                "yellow",
                Rgb::new(255, 255, 0),
                store::NOSTORE,
                led::ZERO,
                tid::EXTENDED,
            ),
            (
                "E",
                "magenta",
                Rgb::new(255, 0, 255),
                store::VARSTORE,
                led::BACKLIGHT,
                0x1F,
            ),
            (
                "F",
                "cyan",
                Rgb::new(0, 255, 255),
                store::VARSTORE,
                led::BACKLIGHT,
                tid::STANDARD,
            ),
        ];
        for (id, name, colour, storage, led_id, t) in variants {
            let report = cmd::ext_static(led_id, colour).arg(0, storage).with_tid(t);
            let result = describe(d.send_raw(report));
            println!(
                "\n  [{id}] static {name}: storage {storage:#04x}, LED {led_id:#04x}, transaction {t:#04x} -> {result}"
            );
            let seen = ask(&format!(
                "      Is the whole keyboard {name} now? [y/n, or type what you see] "
            ));
            log.push(format!("{label} [{id}] {name}: {result}; seen: {seen}"));
        }
        let mut frame =
            vec![vec![Rgb::new(255, 255, 255); razer_core::layout::COLS]; razer_core::layout::ROWS];
        frame[0][1] = Rgb::new(255, 0, 0);
        let result = d
            .set_custom_frame(&frame)
            .map(|_| "accepted".to_string())
            .unwrap_or_else(|e| e.to_string());
        println!("\n  [G] custom frame, all white with red Esc -> {result}");
        let seen = ask("      Is it white with a red Esc? [y/n] ");
        log.push(format!("{label} [G] custom white: {result}; seen: {seen}"));
    }

    println!("\n----- copy everything below into the chat -----");
    for l in &log {
        println!("{l}");
    }
    Ok(())
}

fn parse_stage(s: &str) -> Result<(u16, u16)> {
    let s = s.to_ascii_lowercase();
    match s.split_once('x') {
        Some((x, y)) => Ok((x.parse()?, y.parse()?)),
        None => {
            let v = s.parse()?;
            Ok((v, v))
        }
    }
}

fn mouse(cmd: MouseCmd) -> Result<()> {
    let mut api = api()?;
    if let MouseCmd::ChargeColor { color } = &cmd {
        let mut d = open(&mut api, Model::ViperUltimateWireless)
            .context("the charging colour goes through the wireless dongle")?;
        let c = if color.eq_ignore_ascii_case("default") {
            None
        } else {
            Some(color.parse::<Rgb>().map_err(anyhow::Error::msg)?)
        };
        d.set_charge_colour(c)?;
        return Ok(());
    }
    let mut m = open_mouse(&mut api)?;
    match cmd {
        MouseCmd::Effect(e) => m.set_effect(&e.to_effect()?)?,
        MouseCmd::Brightness { percent: None } => println!("{}%", m.brightness()?),
        MouseCmd::Brightness { percent: Some(p) } => m.set_brightness(p)?,
        MouseCmd::Dpi { x: None, .. } => {
            let (x, y) = m.dpi()?;
            println!("{x} x {y}");
        }
        MouseCmd::Dpi { x: Some(x), y } => m.set_dpi(x, y.unwrap_or(x))?,
        MouseCmd::Stages { values, active } if values.is_empty() => {
            let _ = active;
            println!("{}", fmt_stages(&m.dpi_stages()?));
        }
        MouseCmd::Stages { values, active } => {
            let stages = values
                .iter()
                .map(|v| parse_stage(v))
                .collect::<Result<Vec<_>>>()?;
            m.set_dpi_stages(&DpiStages { active, stages })?;
        }
        MouseCmd::Poll { hz: None } => println!("{} Hz", m.polling_rate()?),
        MouseCmd::Poll { hz: Some(hz) } => m.set_polling_rate(hz)?,
        MouseCmd::Battery => {
            let b = m.battery()?;
            println!(
                "{}%{}",
                b.percent,
                if b.charging { " (charging)" } else { "" }
            );
        }
        MouseCmd::Sleep { seconds: None } => println!("{} s", m.idle_time()?),
        MouseCmd::Sleep { seconds: Some(s) } => m.set_idle_time(s)?,
        MouseCmd::LowBattery { percent: None } => println!("{}%", m.low_battery_threshold()?),
        MouseCmd::LowBattery { percent: Some(p) } => m.set_low_battery_threshold(p)?,
        MouseCmd::Led { id } => {
            m.set_led_override(Some(id));
            m.set_effect(&Effect::Static {
                color: Rgb::new(0, 255, 0),
            })?;
            println!("Sent static green to LED id {id:#04x}");
        }
        MouseCmd::ChargeColor { .. } => unreachable!(),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn cli_definition_is_valid() {
        Cli::command().debug_assert();
    }

    #[test]
    fn parses_examples() {
        for args in [
            "razerctl keyboard effect static #ff0000",
            "razerctl keyboard effect breathing red blue",
            "razerctl keyboard effect wave rtl",
            "razerctl keyboard effect custom --base 202020 --underglow off --key wasd=red",
            "razerctl mouse stages 800 1600x1200 3200 --active 2",
            "razerctl mouse dpi 1600",
            "razerctl keyboard game-mode on",
            "razerctl apply games",
        ] {
            Cli::try_parse_from(args.split(' ')).unwrap_or_else(|e| panic!("{args}: {e}"));
        }
        assert_eq!(parse_stage("1600X1200").unwrap(), (1600, 1200));
    }
}
