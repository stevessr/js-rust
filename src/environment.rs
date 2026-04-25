use std::sync::{Arc, Mutex};
use std::collections::HashMap;
use crate::value::{JsValue, PropertyDescriptor};

pub struct Binding {
    pub value: JsValue,
    pub is_const: bool,
    pub initialized: bool,
}

pub struct Environment {
    pub bindings: HashMap<String, Binding>,
    pub object_binding: Option<JsValue>,
    pub parent: Option<Arc<Mutex<Environment>>>,
}

impl Environment {
    pub fn new() -> Self {
        Environment {
            bindings: HashMap::new(),
            object_binding: None,
            parent: None,
        }
    }

    pub fn new_with_parent(parent: Arc<Mutex<Environment>>) -> Self {
        Environment {
            bindings: HashMap::new(),
            object_binding: None,
            parent: Some(parent),
        }
    }

    pub fn new_with_object(obj: JsValue, parent: Arc<Mutex<Environment>>) -> Self {
        Environment {
            bindings: HashMap::new(),
            object_binding: Some(obj),
            parent: Some(parent),
        }
    }

    pub fn define(&mut self, name: String, is_const: bool, initialized: bool) {
        self.bindings.insert(name, Binding {
            value: JsValue::Undefined,
            is_const,
            initialized,
        });
    }

    pub fn set(&mut self, name: String, value: JsValue) {
        self.bindings.insert(name, Binding {
            value,
            is_const: false,
            initialized: true,
        });
    }

    pub fn initialize(&mut self, name: &str, value: JsValue) -> Result<(), String> {
        if let Some(binding) = self.bindings.get_mut(name) {
            binding.value = value.clone();
            binding.initialized = true;
            if let Some(JsValue::Object(o)) = &self.object_binding {
                o.lock().unwrap().properties.insert(name.to_string(), PropertyDescriptor::default_data(value));
            }
            Ok(())
        } else {
            Err(format!("{} is not defined", name))
        }
    }

    pub fn assign(&mut self, name: &str, value: JsValue) -> Result<(), String> {
        if let Some(binding) = self.bindings.get_mut(name) {
            if !binding.initialized {
                return Err(format!("Cannot access '{}' before initialization", name));
            }
            if binding.is_const {
                return Err(format!("TypeError: Assignment to constant variable '{}'", name));
            }
            binding.value = value.clone();
            if let Some(JsValue::Object(o)) = &self.object_binding {
                o.lock().unwrap().properties.insert(name.to_string(), PropertyDescriptor::default_data(value));
            }
            return Ok(());
        }

        if let Some(JsValue::Object(o)) = &self.object_binding {
            o.lock().unwrap().properties.insert(name.to_string(), PropertyDescriptor::default_data(value));
            return Ok(());
        }

        if let Some(parent) = &self.parent {
            parent.lock().unwrap().assign(name, value)
        } else {
            Err(format!("{} is not defined", name))
        }
    }

    pub fn get(&self, name: &str) -> Result<JsValue, String> {
        if let Some(binding) = self.bindings.get(name) {
            if !binding.initialized {
                return Err(format!("Cannot access '{}' before initialization", name));
            }
            return Ok(binding.value.clone());
        }

        if let Some(JsValue::Object(o)) = &self.object_binding {
            let data = o.lock().unwrap();
            if let Some(desc) = data.properties.get(name) { 
                return Ok(desc.value.clone().unwrap_or(JsValue::Undefined)); 
            }
        }

        if let Some(parent) = &self.parent {
            parent.lock().unwrap().get(name)
        } else {
            Err(format!("{} is not defined", name))
        }
    }

    pub fn get_parent(&self) -> Option<Arc<Mutex<Environment>>> {
        self.parent.clone()
    }
}
