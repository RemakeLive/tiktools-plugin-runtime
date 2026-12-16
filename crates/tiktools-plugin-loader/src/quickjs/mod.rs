//! Owner thread and policy adapter for the prebuilt JavaScript runtime.
//!
//! Plugins are authored in TypeScript, compiled to JavaScript ahead of time,
//! and executed by the signed QuickJS library. There is no runtime transpiler and
//! no Node.js dependency: guest code runs in a fresh QuickJS context with
//! deny-by-default host capabilities.
//!
//! Threading: a QuickJS runtime is `!Send`, while `PluginInstance` must be
//! `Send`. Each plugin therefore runs on one dedicated owner thread that
//! serves the manager's call queue directly. The runtime never crosses
//! threads: only plain bytes move over the queue, and only the owner thread
//! runs guest code or drains the event loop.
//!
//! The owner sleeps with no timeout while idle: plugin commands and
//! host-event wakes (native callbacks, async completions, and finalizers
//! posted from other threads) are the only work sources, so an idle plugin
//! consumes zero recurring wakeups.
//!
//! Protocol: the host sends `PluginCall` JSON and the guest answers
//! `PluginCallResult` JSON through its `call(request, context)` export.
//!
//! Native addons (napi-rs `.node` binaries) are opt-in per plugin through
//! the manifest `nativeAddons` list, and only for explicitly trusted
//! manifests (see `native_addons_allowed`).

mod events;
mod host;
mod runtime;
pub(crate) use runtime::untrusted_native_addons;
pub use runtime::{native_addons_allowed, QuickJsPluginRuntime};
