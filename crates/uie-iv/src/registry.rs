//! Private, type-erased storage. Every entry contains an Arc of its exact key type.

use std::any::{type_name, Any, TypeId};
use std::collections::{hash_map::Entry, HashMap};
use std::sync::Arc;

use uie_core::accelerator::AcceleratorProbe;
use uie_core::resource::{InferenceStateBudget, MemoryBudget};
use uie_embeddings::TextEmbedder;

use crate::uie::{AcceptanceProfile, ModelLoaderSet};
use crate::{IvError, Key, Named};

#[derive(Default)]
pub(crate) struct Registry {
    entries: HashMap<(TypeId, Named), Box<dyn Any + Send + Sync>>,
}

impl Registry {
    pub(crate) fn bind<T: ?Sized + Send + Sync + 'static>(
        &mut self,
        key: Key<T>,
        provider: Arc<T>,
    ) -> Result<(), IvError> {
        match self.entries.entry((TypeId::of::<T>(), key.name)) {
            Entry::Occupied(_) => Err(duplicate(key)),
            Entry::Vacant(entry) => {
                entry.insert(Box::new(provider));
                Ok(())
            }
        }
    }

    pub(crate) fn replace<T: ?Sized + Send + Sync + 'static>(
        &mut self,
        key: Key<T>,
        provider: Arc<T>,
    ) {
        self.entries
            .insert((TypeId::of::<T>(), key.name), Box::new(provider));
    }

    pub(crate) fn get<T: ?Sized + Send + Sync + 'static>(
        &self,
        key: Key<T>,
    ) -> Result<&Arc<T>, IvError> {
        self.entries
            .get(&(TypeId::of::<T>(), key.name))
            .map(|value| {
                value
                    .downcast_ref::<Arc<T>>()
                    .expect("registry entries contain Arc of the exact key type")
            })
            .ok_or_else(|| missing(key))
    }

    pub(crate) fn default_with<T: ?Sized + Send + Sync + 'static>(
        &mut self,
        create: impl FnOnce() -> Arc<T>,
    ) {
        self.entries
            .entry((TypeId::of::<T>(), Named::Default))
            .or_insert_with(|| Box::new(create()));
    }
}

// Keep the preexisting errors for the six default services, including when
// callers use generic registration. Other keys carry type and qualifier data.
fn default_slot<T: ?Sized + 'static>(key: Key<T>) -> Option<&'static str> {
    if key.name != Named::Default {
        return None;
    }
    let ty = TypeId::of::<T>();
    [
        (TypeId::of::<dyn AcceptanceProfile>(), "acceptance_profile"),
        (TypeId::of::<dyn ModelLoaderSet>(), "loader_set"),
        (TypeId::of::<dyn MemoryBudget>(), "memory_budget"),
        (
            TypeId::of::<dyn InferenceStateBudget>(),
            "inference_state_budget",
        ),
        (TypeId::of::<dyn AcceleratorProbe>(), "accelerator_probe"),
        (TypeId::of::<dyn TextEmbedder>(), "text_embedder"),
    ]
    .into_iter()
    .find_map(|(slot_type, name)| (ty == slot_type).then_some(name))
}

fn duplicate<T: ?Sized + 'static>(key: Key<T>) -> IvError {
    match default_slot(key) {
        Some(slot) => IvError::Duplicate(slot),
        None => IvError::DuplicateKey {
            service: type_name::<T>(),
            name: key.name,
        },
    }
}

fn missing<T: ?Sized + 'static>(key: Key<T>) -> IvError {
    match default_slot(key) {
        Some(slot) => IvError::Unbound(slot),
        None => IvError::UnboundKey {
            service: type_name::<T>(),
            name: key.name,
        },
    }
}
