#[path = "../addon_support/mod.rs"]
mod addon_support;
mod pack;

use std::path::PathBuf;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let [directory]: [PathBuf; 1] = std::env::args_os()
        .skip(1)
        .map(PathBuf::from)
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| "usage: patchcrawler <game directory>")?;
    let installed = pack::install(&directory)?;
    println!("Installed Patchcrawler into {}", installed.display());
    Ok(())
}
