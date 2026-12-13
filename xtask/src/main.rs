//! Project helper, run as `cargo xtask <command>`.
//!
//! * `cargo xtask new-pedal <crate_name> "<Display Name>"` scaffolds a new plugin from
//!   `templates/pedal`, registers it in the workspace and in `bundler.toml`.
//! * Everything else (`bundle`, `bundle-universal`, ...) goes to NIH-plug's bundler, e.g.
//!   `cargo xtask bundle razorback --release`.

use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

fn main() -> nih_plug_xtask::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("new-pedal") {
        if let Err(e) = new_pedal(&args[1..]) {
            eprintln!("error: {e}");
            std::process::exit(1);
        }
        return Ok(());
    }
    nih_plug_xtask::main()
}

fn new_pedal(args: &[String]) -> Result<(), String> {
    let crate_name = args
        .first()
        .ok_or("usage: cargo xtask new-pedal <crate_name> \"<Display Name>\"")?
        .to_lowercase()
        .replace('-', "_");
    if !crate_name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        || !crate_name.starts_with(|c: char| c.is_ascii_alphabetic())
    {
        return Err("crate name must be letters, digits and underscores, starting with a letter".into());
    }
    let display = args.get(1).cloned().unwrap_or_else(|| title_case(&crate_name));
    let struct_name: String = title_case(&crate_name).replace(' ', "");

    let root = workspace_root();
    let dest = root.join("plugins").join(&crate_name);
    if dest.exists() {
        return Err(format!("{} already exists", dest.display()));
    }

    // A stable 16-character VST3 class id derived from the crate name.
    let mut h = DefaultHasher::new();
    ("powerg-rage", &crate_name).hash(&mut h);
    let vst3_id = format!("PGR{:013X}", h.finish() & 0x000F_FFFF_FFFF_FFFF);
    let vst3_id: String = vst3_id.chars().take(16).collect();

    let replace = |s: &str| {
        s.replace("{{crate_name}}", &crate_name)
            .replace("{{StructName}}", &struct_name)
            .replace("{{Display Name}}", &display)
            .replace("{{VST3_ID}}", &vst3_id)
    };

    copy_template(&root.join("templates/pedal"), &dest, &replace)?;

    // Register in the workspace.
    let cargo_toml = root.join("Cargo.toml");
    let text = fs::read_to_string(&cargo_toml).map_err(|e| e.to_string())?;
    let marker = "    \"plugins/ragehead\",\n";
    let entry = format!("    \"plugins/{crate_name}\",\n");
    let text = if text.contains(marker) {
        text.replacen(marker, &format!("{marker}{entry}"), 1)
    } else {
        return Err("could not find the plugin list in Cargo.toml; add the crate to [workspace] members by hand".into());
    };
    fs::write(&cargo_toml, text).map_err(|e| e.to_string())?;

    let bundler = root.join("bundler.toml");
    let mut b = fs::read_to_string(&bundler).unwrap_or_default();
    b.push_str(&format!("\n[{crate_name}]\nname = \"PowerG {display}\"\n"));
    fs::write(&bundler, b).map_err(|e| e.to_string())?;

    println!("Created plugins/{crate_name} ({display}).");
    println!("Try it:  cargo xtask bundle {crate_name} --release");
    println!("Or run it standalone:  cargo run -p {crate_name} --release");
    Ok(())
}

fn copy_template(src: &Path, dest: &Path, replace: &dyn Fn(&str) -> String) -> Result<(), String> {
    fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    for entry in fs::read_dir(src).map_err(|e| format!("{}: {e}", src.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().trim_end_matches(".tmpl").to_string();
        let target = dest.join(name);
        if path.is_dir() {
            copy_template(&path, &target, replace)?;
        } else {
            let text = fs::read_to_string(&path).map_err(|e| e.to_string())?;
            fs::write(&target, replace(&text)).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn title_case(s: &str) -> String {
    s.split('_')
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_ascii_uppercase().to_string() + c.as_str()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn workspace_root() -> PathBuf {
    let here = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    here.parent().map(Path::to_path_buf).unwrap_or(here)
}
