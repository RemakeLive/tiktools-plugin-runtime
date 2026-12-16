# TikTools Plugin Runtime

Runtime discovery, process transport, QuickJS and native addon support, package format and registry client for TikTools. The application retains installation policy, publisher trust, permissions and user state.

The workspace depends on the shared [plugin SDK](https://github.com/RemakeLive/tiktools-plugin-sdk). Consumers pin a full commit in Cargo.toml. Keep the loader's default features disabled on portable hosts and opt into native plugins and Node-API separately.

Run `cargo test --locked --workspace` with Rust 1.100 or newer. Windows builds need an MSVC developer environment. CI also checks the isolated timeout fixture, Linux musl selection and portable mode. The Node-API fixture under tests is an intentional local mock.

Extracted from RemakeLive/TikTools-app at 18b7bb41a under the MIT license.
