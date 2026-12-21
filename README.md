# TikTools Plugin Runtime

Runtime discovery, process transport, QuickJS and native addon support, package format, registry client and transactional package installer for TikTools. The application retains installation policy, publisher trust, permissions and user state.

The workspace depends on the shared [plugin SDK](https://github.com/RemakeLive/tiktools-plugin-sdk). Consumers pin a full commit in Cargo.toml. Keep the loader's default features disabled on portable hosts and opt into native plugins and Node-API separately.

Run `cargo test --locked --workspace` with Rust 1.100 or newer. Windows builds need an MSVC developer environment. CI also checks the isolated timeout fixture, Linux musl selection and portable mode. The Node-API fixture under tests is an intentional local mock.

Extracted from RemakeLive/TikTools-app at 18b7bb41a under the MIT license.

## Installer interface

`tiktools-plugin-installer` exposes the transactional package store, installer
configuration, source resolution, receipt/update management, and job reporting.
The host supplies `ActivationHooks`, an optional `ArtifactCompiler`, its trust
store and install policy. Its lifecycle uses prepared packages, preview and
consent before commit; removal and rollback share the same package-store
boundary. Application control methods and permission/admission decisions stay
in TikTools-app.

The crate has unit and integration tests, plus an opt-in staging registry
test. Its production dependencies leave the process-wide TLS provider to the
host. Tests initialize a provider in their own process.

## JavaScript runtime

The `napi-vm` manifest identifier remains compatible with existing JavaScript plugins. The worker uses the [JS client](https://github.com/RemakeLive/tiktools-js-runtime) to load a verified prebuilt library. This workspace no longer compiles QuickJS or the Node-API shim. The loader still validates package trust, selects native aliases, enforces event limits and owns the generation and admission queue. A worker drives exactly one thread-bound VM through creation, calls, wake notifications and teardown.

The first build requires curl and access to the pinned GitHub release. First run `cargo fetch --locked` online to cache the pinned Git checkouts and registry dependencies. Offline builds can set `CARGO_NET_OFFLINE=true` and point `TIKTOOLS_JS_CACHE_DIR` at the hash-named binary cache. Keep the client revision aligned with TikTools-app. The FFI backend runs inside the host process.

### Experimental host-view sandbox

The view session launcher in the loader owns the Bubblewrap policy on Linux.
It starts a host-verified rquickjs worker with separate namespaces, a cleared
environment, no writable host mounts, and only the worker and system libraries
mounted read-only. Other platforms and sandbox startup failures are unsupported
and never fall back to launching the worker directly. The browser renderer and
plugin permissions remain outside this crate.

This is experimental and does not enable untrusted installed plugins. The app
conformance workflow passes the worker binary to the loader's roundtrip
example and tests the three HTML/Vue delivery paths in Chromium.
