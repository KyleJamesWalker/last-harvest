#![cfg_attr(
    all(windows, feature = "modding", not(debug_assertions)),
    windows_subsystem = "windows"
)]
//! The sprite editor, or with `modding` the mod editor: in a window, or in a web page.

#[cfg(all(feature = "modding", not(target_arch = "wasm32")))]
mod desk;
#[cfg(all(feature = "modding", not(target_arch = "wasm32")))]
mod files;
#[cfg(all(feature = "modding", not(target_arch = "wasm32")))]
mod hand;
#[cfg(all(feature = "modding", not(target_arch = "wasm32")))]
mod keyboard;
#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(all(feature = "modding", not(target_arch = "wasm32")))]
mod play;
#[cfg(not(target_arch = "wasm32"))]
mod remote;
#[cfg(not(target_arch = "wasm32"))]
mod sound_io;
#[cfg(target_arch = "wasm32")]
mod web;

#[cfg(not(target_arch = "wasm32"))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    native::main()
}

#[cfg(target_arch = "wasm32")]
fn main() {
    web::main();
}
