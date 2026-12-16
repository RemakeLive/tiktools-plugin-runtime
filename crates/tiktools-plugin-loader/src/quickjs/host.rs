//! Transport adapter. The plugin manager retains admission, native alias
//! selection, event validation and worker ownership.
use super::{events::EventsPush, runtime::WakeNotifier};
use serde_json::Value;
use std::{collections::HashMap, path::PathBuf, sync::Arc};
use tiktools_js_client::{JsClient, Notification, Plugin, Request};

pub(super) type NativeAliases = HashMap<String, PathBuf>;
pub(super) struct HostConfig {
    pub name: String,
    pub version: String,
    pub directory: PathBuf,
    pub entry: String,
    pub aliases: NativeAliases,
    pub events: Option<Arc<EventsPush>>,
    pub wake: WakeNotifier,
}

pub(super) struct QuickJsHost(JsClient);
impl QuickJsHost {
    pub(super) fn load(config: HostConfig) -> Result<Self, String> {
        let HostConfig {
            name,
            version,
            directory,
            entry,
            aliases,
            events,
            wake,
        } = config;
        let plugin = name.clone();
        let emit = events.is_some();
        let mut client = JsClient::new(Arc::new(move |message| {
            match message {
                Notification::Wake => wake(),
                Notification::Emit(value) => events
                    .as_ref()
                    .ok_or("event publishing denied")?
                    .push_one(&value)?,
                Notification::EmitMany(value) => {
                    return events
                        .as_ref()
                        .ok_or("event publishing denied")?
                        .push_many(&value)
                        .map(Value::from)
                }
                Notification::Console { level, text } => match level.as_str() {
                    "error" => tracing::error!(plugin = %plugin, "guest: {text}"),
                    "warn" => tracing::warn!(plugin = %plugin, "guest: {text}"),
                    "debug" => tracing::debug!(plugin = %plugin, "guest: {text}"),
                    _ => tracing::info!(plugin = %plugin, "guest: {text}"),
                },
                _ => return Err("unexpected plugin notification".into()),
            }
            Ok(Value::Null)
        }))?;
        client.request(Request::Create(Plugin {
            name,
            version,
            directory,
            entry,
            aliases,
            events: emit,
        }))?;
        Ok(Self(client))
    }
    pub(super) fn call(&mut self, request: &Value, context: &Value) -> Result<Value, String> {
        self.0.request(Request::Call {
            request: request.clone(),
            context: context.clone(),
        })
    }
    pub(super) fn pump(&mut self) -> Result<(), crate::PluginLoaderError> {
        self.0
            .request(Request::Pump)
            .map(|_| ())
            .map_err(crate::PluginLoaderError::Runtime)
    }
    pub(super) fn unload(&mut self) -> Result<(), String> {
        self.0.request(Request::Destroy).map(|_| ())
    }
}
