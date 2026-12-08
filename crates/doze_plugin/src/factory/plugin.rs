use crate::{
    PluginApi,
    extensions::{Bridge, Extension, IntoPayload},
    plugin::{Plugin, descriptor::PluginDescriptor},
};

use std::marker::PhantomData;

/// Collects plugin definitions and hands them to a backend's entry point.
#[derive(Clone)]
pub struct PluginFactoryBuilder<A: PluginApi> {
    definitions: Vec<PluginDefinition<A>>,
}

impl<A: PluginApi> IntoIterator for PluginFactoryBuilder<A> {
    type Item = PluginDefinition<A>;
    type IntoIter = std::vec::IntoIter<PluginDefinition<A>>;

    fn into_iter(self) -> Self::IntoIter {
        self.definitions.into_iter()
    }
}

impl<A: PluginApi> PluginFactoryBuilder<A> {
    /// Creates an empty factory.
    pub fn new() -> Self {
        Self {
            definitions: Vec::new(),
        }
    }
    /// Every definition collected so far.
    pub fn get_definitions(&self) -> &[PluginDefinition<A>] {
        &self.definitions
    }
    /// Adds a plugin definition to the factory.
    pub fn add_plugin(mut self, definition: PluginDefinition<A>) -> Self {
        self.definitions.push(definition);
        self
    }
}

/// A fully assembled plugin: its constructor, metadata, context and extensions.
#[derive(Clone)]
pub struct PluginDefinition<A: PluginApi> {
    /// Instantiates a fresh plugin instance.
    pub creator: fn() -> Box<dyn Plugin>,
    /// Host-facing metadata.
    pub descriptor: PluginDescriptor,
    /// Per-backend context (currently empty).
    pub context: PluginContext,
    /// The plugin's extensions, wrapped for this backend.
    pub extensions: Vec<A::Extension>,
}

/// Builds a [`PluginDefinition`] by accumulating creator, descriptor and
/// extensions.
pub struct PluginBuilder<A: PluginApi, P: Plugin> {
    creator: Option<fn() -> Box<dyn Plugin>>,
    descriptor: Option<PluginDescriptor>,
    context: Option<PluginContext>,
    extensions: Vec<A::Extension>,

    _api: PhantomData<A>,
    _plugin: PhantomData<P>,
}

impl<A: PluginApi, P: Plugin> Default for PluginBuilder<A, P> {
    fn default() -> Self {
        Self {
            creator: None,
            descriptor: None,
            context: None,
            extensions: Vec::new(),
            _api: PhantomData,
            _plugin: PhantomData,
        }
    }
}

impl<A: PluginApi, P: Plugin> PluginBuilder<A, P> {
    /// Sets the plugin constructor.
    pub fn set_creator(mut self, creator: fn() -> Box<dyn Plugin>) -> Self {
        self.creator = Some(creator);
        self
    }
    /// Sets the plugin descriptor.
    pub fn set_descriptor(mut self, descriptor: PluginDescriptor) -> Self {
        self.descriptor = Some(descriptor);
        self
    }
    /// Sets the per-backend context.
    pub fn set_context(mut self, context: PluginContext) -> Self {
        self.context = Some(context);
        self
    }
    /// Adds an extension, converting it into the backend's payload type.
    pub fn add_extension<E>(mut self, extension: E) -> Self
    where
        E: Extension + IntoPayload<A::Extension>,
    {
        self.extensions.push(<A::Extension as Bridge>::wrap(extension));
        self
    }
}

impl<A: PluginApi, P: Plugin> Into<PluginDefinition<A>> for PluginBuilder<A, P> {
    fn into(self) -> PluginDefinition<A> {
        PluginDefinition {
            creator: self.creator.expect("plugin creator not specified"),
            descriptor: self
                .descriptor
                .clone()
                .expect("plugin descriptor not provided"),
            context: self.context.unwrap_or_default(),
            extensions: self.extensions,
        }
    }
}

/// Per-backend construction context. Currently empty; reserved for future
/// backend-specific configuration so `PluginBuilder`'s shape stays stable.
#[derive(Clone, Default)]
pub struct PluginContext;

impl PluginContext {
    // ponytail: reserved for per-backend context (e.g. a bound on the event queue).
    // Empty until a backend actually needs it; `set_context` keeps the builder API stable.
}
