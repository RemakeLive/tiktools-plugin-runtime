# TikTools Plugin Runtime

Runtime discovery, process transport, QuickJS and native addon support, package format and registry client for TikTools. The application retains installation policy, publisher trust, permissions and user state.

The workspace depends on the shared [plugin SDK](https://github.com/RemakeLive/tiktools-plugin-sdk). Consumers pin a full commit in Cargo.toml. Keep the loader's default features disabled on portable hosts and opt into native plugins and Node-API separately.

Run `cargo test --locked --workspace` with Rust 1.100 or newer. Windows builds need an MSVC developer environment. CI also checks the isolated timeout fixture, Linux musl selection and portable mode. The Node-API fixture under tests is an intentional local mock.

Extracted from RemakeLive/TikTools-app at 18b7bb41a under the MIT license.

## JavaScript runtime

The `napi-vm` manifest identifier remains compatible with existing JavaScript plugins. The worker uses the [JS client](https://github.com/RemakeLive/tiktools-js-runtime) to load a verified prebuilt library. This workspace no longer compiles QuickJS or the Node-API shim. The loader still validates package trust, selects native aliases, enforces event limits and owns the generation and admission queue. A worker drives exactly one thread-bound VM through creation, calls, wake notifications and teardown.

The first build requires curl and access to the pinned GitHub release. First run `cargo fetch --locked` online to cache the pinned Git checkouts and registry dependencies. Offline builds can set `CARGO_NET_OFFLINE=true` and point `TIKTOOLS_JS_CACHE_DIR` at the hash-named binary cache. Keep the client revision aligned with TikTools-app. The FFI backend runs inside the host process.
