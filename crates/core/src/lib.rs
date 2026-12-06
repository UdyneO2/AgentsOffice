//! Sweeper core: logika inti tanpa UI. Dipakai oleh app web (WASM) dan APK, dan bisa diuji di host.

pub mod ai;
pub mod discussion;
pub mod failover;
pub mod markdown;
pub mod model;
pub mod orchestrator;
pub mod presence;
pub mod tool_loop;
pub mod tts;
pub mod tools;
pub mod update;

#[cfg(feature = "reqwest-client")]
pub mod http;
