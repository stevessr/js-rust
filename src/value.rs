use std::sync::{Arc, Mutex};
use std::collections::HashMap;
use crate::ast::Statement;
use std::fmt;
use regress;

#[derive(Debug, Clone)]
pub struct PropertyDescriptor {
    pub value: Option<JsValue>,
    pub get: Option<JsValue>,
    pub set: Option<JsValue>,
    pub writable: Option<bool>,
    pub enumerable: Option<bool>,
    pub configurable: Option<bool>,
}

impl PropertyDescriptor {
    pub fn default_data(value: JsValue) -> Self {
        Self {
            value: Some(value),
            get: None,
            set: None,
            writable: Some(true),
            enumerable: Some(true),
            configurable: Some(true),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ObjectData {
    pub properties: HashMap<String, PropertyDescriptor>,
    pub prototype: Option<JsValue>,
    pub extensible: bool,
}

pub struct GeneratorResult {
    pub value: Result<JsValue, JsValue>,
    pub done: bool,
}

#[derive(Debug, Clone)]
pub enum GenAction {
    Next(JsValue),
    Throw(JsValue),
    Return(JsValue),
}

pub struct GeneratorState {
    pub sender: std::sync::mpsc::Sender<GenAction>,
    pub receiver: std::sync::mpsc::Receiver<GeneratorResult>,
    pub thread_handle: Option<std::thread::JoinHandle<()>>,
    pub done: bool,
}

#[derive(Clone)]
pub enum JsValue {
    Number(f64),
    BigInt(i128),
    String(String),
    Boolean(bool),
    Null,
    Undefined,
    NativeFunction {
        func: Arc<dyn Fn(&mut crate::interpreter::Interpreter, JsValue, Vec<JsValue>) -> Result<JsValue, JsValue> + Send + Sync>,
        properties: Arc<Mutex<HashMap<String, PropertyDescriptor>>>,
        prototype: Option<Box<JsValue>>,
    },
    Function {
        parameters: Vec<crate::ast::BindingPattern>,
        rest_parameter: Option<crate::ast::BindingPattern>,
        body: Vec<Statement>,
        closure: Arc<Mutex<crate::environment::Environment>>,
        properties: Arc<Mutex<HashMap<String, PropertyDescriptor>>>,
        this_binding: Option<Box<JsValue>>,
        prototype: Option<Box<JsValue>>,
        is_async: bool,
        is_generator: bool,
    },
    Generator(Arc<Mutex<GeneratorState>>, Arc<Mutex<Option<JsValue>>>),
    Object(Arc<Mutex<ObjectData>>),
    Array {
        data: Arc<Mutex<Vec<JsValue>>>,
        prototype: Arc<Mutex<Option<JsValue>>>,
    },
    Map(Arc<Mutex<std::collections::HashMap<JsValue, JsValue>>>, Arc<Mutex<Option<JsValue>>>),
    Set(Arc<Mutex<std::collections::HashSet<JsValue>>>, Arc<Mutex<Option<JsValue>>>),
    Proxy(Box<JsValue>, Box<JsValue>),
    Symbol {
        id: u64,
        description: Option<String>,
    },
    RegExp(Arc<regress::Regex>, String, String, Arc<Mutex<usize>>),
}

impl fmt::Debug for JsValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            JsValue::Number(n) => write!(f, "Number({})", n),
            JsValue::BigInt(n) => write!(f, "BigInt({}n)", n),
            JsValue::String(s) => write!(f, "JSString({:?})", s),
            JsValue::Boolean(b) => write!(f, "Boolean({})", b),
            JsValue::Null => write!(f, "null"),
            JsValue::Undefined => write!(f, "undefined"),
            JsValue::NativeFunction { .. } => write!(f, "NativeFunction"),
            JsValue::Function { .. } => write!(f, "Function"),
            JsValue::Generator(..) => write!(f, "Generator"),
            JsValue::Object(_) => write!(f, "Object"),
            JsValue::Array { .. } => write!(f, "Array"),
            JsValue::Map(..) => write!(f, "Map"),
            JsValue::Set(..) => write!(f, "Set"),
            JsValue::Proxy(..) => write!(f, "Proxy"),
            JsValue::Symbol { id, description } => write!(f, "Symbol(id: {}, description: {:?})", id, description),
            JsValue::RegExp(_, pattern, flags, _) => write!(f, "RegExp(/{}/{})", pattern, flags),
        }
    }
}

impl Eq for JsValue {}

impl std::hash::Hash for JsValue {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::mem::discriminant(self).hash(state);
        match self {
            JsValue::Number(n) => {
                if n.is_nan() { 0.hash(state); }
                else if *n == 0.0 { 0.hash(state); }
                else { n.to_bits().hash(state); }
            }
            JsValue::BigInt(n) => n.hash(state),
            JsValue::String(s) => s.hash(state),
            JsValue::Boolean(b) => b.hash(state),
            _ => {}
        }
    }
}

impl PartialEq for JsValue {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (JsValue::Number(a), JsValue::Number(b)) => {
                if a.is_nan() && b.is_nan() { return true; }
                a == b
            }
            (JsValue::BigInt(a), JsValue::BigInt(b)) => a == b,
            (JsValue::String(a), JsValue::String(b)) => a == b,
            (JsValue::Boolean(a), JsValue::Boolean(b)) => a == b,
            (JsValue::Null, JsValue::Null) => true,
            (JsValue::Undefined, JsValue::Undefined) => true,
            (JsValue::NativeFunction { func: a, .. }, JsValue::NativeFunction { func: b, .. }) => Arc::ptr_eq(a, b),
            (JsValue::Function { properties: a, .. }, JsValue::Function { properties: b, .. }) => Arc::ptr_eq(a, b),
            (JsValue::Generator(a, _), JsValue::Generator(b, _)) => Arc::ptr_eq(a, b),
            (JsValue::Object(a), JsValue::Object(b)) => Arc::ptr_eq(a, b),
            (JsValue::Array { data: a, .. }, JsValue::Array { data: b, .. }) => Arc::ptr_eq(a, b),
            (JsValue::Symbol { id: id1, .. }, JsValue::Symbol { id: id2, .. }) => id1 == id2,
            _ => false,
        }
    }
}

impl fmt::Display for JsValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.to_string_js())
    }
}

impl JsValue {
    pub fn new_native(f: Arc<dyn Fn(&mut crate::interpreter::Interpreter, JsValue, Vec<JsValue>) -> Result<JsValue, JsValue> + Send + Sync>) -> Self {
        JsValue::NativeFunction {
            func: f,
            properties: Arc::new(Mutex::new(HashMap::new())),
            prototype: None,
        }
    }

    pub fn is_object(&self) -> bool {
        matches!(self, JsValue::Object(_) | JsValue::Array { .. } | JsValue::Function { .. } | JsValue::NativeFunction { .. } | JsValue::Map(..) | JsValue::Set(..) | JsValue::Proxy(..) | JsValue::Generator(..) | JsValue::RegExp(..))
    }

    pub fn is_function(&self) -> bool {
        matches!(self, JsValue::Function { .. } | JsValue::NativeFunction { .. })
    }

    pub fn lock_object(&self) -> Option<std::sync::Arc<std::sync::Mutex<ObjectData>>> {
        if let JsValue::Object(o) = self {
            Some(o.clone())
        } else {
            None
        }
    }

    pub fn get_properties_mutex(&self) -> Option<Arc<Mutex<HashMap<String, PropertyDescriptor>>>> {
        match self {
            JsValue::Object(o) => { None }
            JsValue::Function { properties, .. } | JsValue::NativeFunction { properties, .. } => Some(properties.clone()),
            _ => None,
        }
    }

    pub fn lock_object_data(&self) -> Option<std::sync::MutexGuard<'_, ObjectData>> {
        match self {
            JsValue::Object(o) => Some(o.lock().unwrap()),
            _ => None,
        }
    }

    pub fn to_number(&self) -> f64 {
        match self {
            JsValue::Number(n) => *n,
            JsValue::String(s) => s.parse().unwrap_or(std::f64::NAN),
            JsValue::Boolean(b) => if *b { 1.0 } else { 0.0 },
            JsValue::Null => 0.0,
            JsValue::Undefined => std::f64::NAN,
            JsValue::Object(o) => {
                if let Some(v) = o.lock().unwrap().properties.get("\0primitive").and_then(|d| d.value.as_ref()) {
                    return v.to_number();
                }
                std::f64::NAN
            }
            _ => std::f64::NAN,
        }
    }

    pub fn to_boolean(&self) -> bool {
        match self {
            JsValue::Number(n) => *n != 0.0 && !n.is_nan(),
            JsValue::BigInt(n) => *n != 0,
            JsValue::String(s) => !s.is_empty(),
            JsValue::Boolean(b) => *b,
            JsValue::Null | JsValue::Undefined => false,
            _ => true,
        }
    }

    pub fn to_string_js(&self) -> String {
        match self {
            JsValue::Number(n) => {
                if n.is_nan() { "NaN".to_string() }
                else if n.is_infinite() { if n.is_sign_positive() { "Infinity".to_string() } else { "-Infinity".to_string() } }
                else { n.to_string() }
            },
            JsValue::BigInt(n) => n.to_string(),
            JsValue::String(s) => s.clone(),
            JsValue::Boolean(b) => b.to_string(),
            JsValue::Null => "null".to_string(),
            JsValue::Undefined => "undefined".to_string(),
            JsValue::Object(obj) => {
                let data = obj.lock().unwrap();
                if let Some(v) = data.properties.get("\0primitive").and_then(|d| d.value.as_ref()) {
                    return v.to_string_js();
                }
                if data.properties.contains_key("message") {
                    let name = data.properties.get("name").and_then(|d| d.value.as_ref()).map(|v| v.to_string_js()).unwrap_or_else(|| "Error".to_string());
                    let msg = data.properties.get("message").and_then(|d| d.value.as_ref()).map(|v| v.to_string_js()).unwrap_or_else(|| "".to_string());
                    if msg.is_empty() { name } else { format!("{}: {}", name, msg) }
                } else {
                    format!("[object Object]")
                }
            },
            JsValue::Array { data, .. } => {
                let items: Vec<String> = data.lock().unwrap().iter().map(|v| v.to_string_js()).collect();
                items.join(",")
            }
            JsValue::NativeFunction { .. } | JsValue::Function { .. } => "function () { [code] }".to_string(),
            _ => "[object Object]".to_string(),
        }
    }

    pub fn is_truthy(&self) -> bool {
        self.to_boolean()
    }

    pub fn typeof_js(&self) -> String {
        match self {
            JsValue::Number(_) => "number".to_string(),
            JsValue::BigInt(_) => "bigint".to_string(),
            JsValue::String(_) => "string".to_string(),
            JsValue::Boolean(_) => "boolean".to_string(),
            JsValue::Null => "object".to_string(),
            JsValue::Undefined => "undefined".to_string(),
            JsValue::Symbol { .. } => "symbol".to_string(),
            JsValue::Function { .. } | JsValue::NativeFunction { .. } => "function".to_string(),
            _ => "object".to_string(),
        }
    }

    pub fn to_property_key(&self) -> String {
        match self {
            JsValue::Symbol { id, .. } => format!("\0symbol\0{}", id),
            _ => self.to_string_js(),
        }
    }
}
