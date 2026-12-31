// No console window: a double-click opens only the app. Pal Engine still reads the server's
// stdout and stderr through the pipes it passes.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod calls;
mod catalog;
mod chats;
mod comfy;
mod compact;
mod comfy_disk;
mod comfy_flows;
mod comfy_get;
mod comfy_loras;
mod comfy_lora_shop;
mod comfy_market;
mod comfy_progress;
mod comfy_ready;
mod comfy_recipes;
mod config;
mod connect;
mod control;
mod elevenlabs;
mod doings;
mod sessions;
mod downloads;
mod edge;
mod engine;
mod gguf;
mod graphics;
mod helper;
mod hub;
mod language;
mod lifecycle;
mod logging;
mod machine;
mod improve;
mod made;
mod media;
mod pal;
mod address;
mod offering;
mod presets;
mod presence;
mod prices;
mod programs;
mod rated;
mod relay;
mod remembered;
mod room;
mod routing;
mod server;
mod short;
mod signin;
mod site_login;
mod sound;
mod speech;
mod store;
mod tiktok;
mod tool_door;
mod tool_specs;
mod takes;
mod sources;
mod tools;
#[cfg(test)]
mod tools_tests;
mod turns;
mod update;
mod upstream;
mod usage;
mod vault;
mod video;

#[cfg(test)]
mod gateway_tests;
#[cfg(test)]
mod hub_tests;

use std::io::Write;
use std::sync::Arc;

fn open() -> (store::Store, usage::Usage) {
    let home = store::Home::find();
    let vault = Arc::new(vault::SystemVault::new(home.key_service.clone()));
    (store::Store::new(vault, home.config_path(), home.old_files.clone()), usage::Usage::new(home.usage_path()))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |name: &str| args.iter().any(|a| a == name);
    if has("--version") {
        let mut out = std::io::stdout();
        let _ = writeln!(out, "{}", env!("CARGO_PKG_VERSION"));
        let _ = out.flush();
        return;
    }
    if has("--serve") {
        let code = pal::run(&args, open);
        let _ = std::io::stdout().flush();
        let _ = std::io::stderr().flush();
        // The stdin watcher may still be blocked in a read: leave without waiting on it.
        std::process::exit(code);
    }
    let (store, usage) = open();
    hub::run(store, usage, store::Home::find().local_dir(), &args);
}
