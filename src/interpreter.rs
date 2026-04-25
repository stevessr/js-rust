use std::sync::{Arc, Mutex};
use crate::ast::*;
use crate::lexer::{Lexer, Token};
use crate::parser::Parser;
use crate::environment::Environment;
use crate::value::{JsValue, PropertyDescriptor, ObjectData};
use std::collections::HashMap;

pub enum EvaluationResult {
    Value(JsValue),
    Return(JsValue),
    TailCall(TailCall),
    Break { value: Option<JsValue>, label: Option<String> },
    Continue { value: Option<JsValue>, label: Option<String> },
    Error(JsValue),
    Empty,
}

impl From<JsValue> for EvaluationResult {
    fn from(v: JsValue) -> Self { EvaluationResult::Value(v) }
}

impl EvaluationResult {
    pub fn into_js_result(self) -> Result<JsValue, JsValue> {
        match self {
            EvaluationResult::Value(v) | EvaluationResult::Return(v) => Ok(v),
            EvaluationResult::Error(e) => Err(e),
            _ => Ok(JsValue::Undefined),
        }
    }
}

pub struct TailCall {
    pub func: JsValue,
    pub args: Vec<JsValue>,
    pub this_binding: JsValue,
}

pub struct Interpreter {
    pub environment: Arc<Mutex<Environment>>,
    pub global_obj: JsValue,
    pub object_proto: JsValue,
    pub func_proto: JsValue,
    pub string_proto: JsValue,
    pub number_proto: JsValue,
    pub boolean_proto: JsValue,
    pub array_proto: JsValue,
    pub map_proto: JsValue,
    pub set_proto: JsValue,
    pub regexp_proto: JsValue,
    pub generator_proto: JsValue,
    pub iterator_symbol: JsValue,
    pub async_iterator_symbol: JsValue,
    pub to_primitive_symbol: JsValue,
    pub symbol_count: u64,
    pub microtask_queue: Arc<Mutex<Vec<JsValue>>>,
    pub active_async_count: Arc<Mutex<usize>>,
}

impl Interpreter {
    pub fn new() -> Self {
        let object_proto = JsValue::Object(Arc::new(Mutex::new(ObjectData { properties: HashMap::new(), prototype: None, extensible: true })));
        let func_proto = JsValue::Object(Arc::new(Mutex::new(ObjectData { properties: HashMap::new(), prototype: Some(object_proto.clone()), extensible: true })));
        let string_proto = JsValue::Object(Arc::new(Mutex::new(ObjectData { properties: HashMap::new(), prototype: Some(object_proto.clone()), extensible: true })));
        let number_proto = JsValue::Object(Arc::new(Mutex::new(ObjectData { properties: HashMap::new(), prototype: Some(object_proto.clone()), extensible: true })));
        let boolean_proto = JsValue::Object(Arc::new(Mutex::new(ObjectData { properties: HashMap::new(), prototype: Some(object_proto.clone()), extensible: true })));

        let mut interp = Interpreter {
            environment: Arc::new(Mutex::new(Environment::new())),
            global_obj: JsValue::Undefined,
            object_proto: object_proto.clone(),
            func_proto: func_proto.clone(),
            string_proto: string_proto.clone(),
            number_proto: number_proto.clone(),
            boolean_proto: boolean_proto.clone(),
            array_proto: JsValue::Undefined,
            map_proto: JsValue::Object(Arc::new(Mutex::new(ObjectData { properties: HashMap::new(), prototype: Some(object_proto.clone()), extensible: true }))),
            set_proto: JsValue::Object(Arc::new(Mutex::new(ObjectData { properties: HashMap::new(), prototype: Some(object_proto.clone()), extensible: true }))),
            regexp_proto: JsValue::Object(Arc::new(Mutex::new(ObjectData { properties: HashMap::new(), prototype: Some(object_proto.clone()), extensible: true }))),
            generator_proto: JsValue::Object(Arc::new(Mutex::new(ObjectData { properties: HashMap::new(), prototype: Some(object_proto.clone()), extensible: true }))),
            iterator_symbol: JsValue::Undefined,
            async_iterator_symbol: JsValue::Undefined,
            to_primitive_symbol: JsValue::Undefined,
            symbol_count: 0,
            microtask_queue: Arc::new(Mutex::new(Vec::new())),
            active_async_count: Arc::new(Mutex::new(0)),
        };

        interp.iterator_symbol = interp.create_symbol(Some("Symbol.iterator".into()));
        interp.async_iterator_symbol = interp.create_symbol(Some("Symbol.asyncIterator".into()));
        interp.to_primitive_symbol = interp.create_symbol(Some("Symbol.toPrimitive".into()));
        
        let global_obj = JsValue::Object(Arc::new(Mutex::new(ObjectData { properties: HashMap::new(), prototype: Some(object_proto.clone()), extensible: true })));
        interp.global_obj = global_obj.clone();
        interp.environment = Arc::new(Mutex::new(Environment::new_with_object(global_obj.clone(), Arc::new(Mutex::new(Environment::new())))));
        interp.environment.lock().unwrap().parent = None;

        {
            // Object.prototype
            {
                let mut d = object_proto.lock_object_data().unwrap();
                d.properties.insert("toString".to_string(), PropertyDescriptor::default_data(JsValue::new_native(Arc::new(|_, t, _| {
                    let n = match t {
                        JsValue::Function { .. } | JsValue::NativeFunction { .. } => "Function",
                        JsValue::Array { .. } => "Array",
                        JsValue::Number(_) => "Number",
                        JsValue::String(_) => "String",
                        JsValue::Boolean(_) => "Boolean",
                        _ => "Object",
                    };
                    Ok(JsValue::String(format!("[object {}]", n)))
                }))));
                d.properties.insert("valueOf".to_string(), PropertyDescriptor::default_data(JsValue::new_native(Arc::new(|_, t, _| Ok(t)))));
                d.properties.insert("hasOwnProperty".to_string(), PropertyDescriptor::default_data(JsValue::new_native(Arc::new(|_, t, args| {
                    let p = args.get(0).cloned().unwrap_or(JsValue::Undefined).to_property_key();
                    match t {
                        JsValue::Object(o) => Ok(JsValue::Boolean(o.lock().unwrap().properties.contains_key(&p))),
                        JsValue::Function { ref properties, .. } | JsValue::NativeFunction { ref properties, .. } => Ok(JsValue::Boolean(properties.lock().unwrap().contains_key(&p))),
                        _ => Ok(JsValue::Boolean(false)),
                    }
                }))));
            }

            // Function.prototype
            {
                let mut d = func_proto.lock_object_data().unwrap();
                d.properties.insert("toString".to_string(), PropertyDescriptor::default_data(JsValue::new_native(Arc::new(|_, _, _| Ok(JsValue::String("function () { [native code] }".into()))))));
            }

            // String.prototype
            {
                let mut d = string_proto.lock_object_data().unwrap();
                d.properties.insert("toString".to_string(), PropertyDescriptor::default_data(JsValue::new_native(Arc::new(|i, t, _| {
                    if let JsValue::String(s) = t { return Ok(JsValue::String(s)); }
                    if let Ok(v) = i.get_property(t, "\0primitive") { if let JsValue::String(s) = v { return Ok(JsValue::String(s)); } }
                    Ok(JsValue::String("[object String]".into()))
                }))));
                d.properties.insert("valueOf".to_string(), PropertyDescriptor::default_data(JsValue::new_native(Arc::new(|i, t, _| {
                    if let JsValue::String(s) = t { return Ok(JsValue::String(s)); }
                    if let Ok(v) = i.get_property(t, "\0primitive") { if let JsValue::String(s) = v { return Ok(JsValue::String(s)); } }
                    Err(i.throw_error("TypeError", "String.prototype.valueOf called on non-string"))
                }))));
            }

            // Number.prototype
            {
                let mut d = number_proto.lock_object_data().unwrap();
                d.properties.insert("toString".to_string(), PropertyDescriptor::default_data(JsValue::new_native(Arc::new(|i, t, _| {
                    if let JsValue::Number(n) = t { return Ok(JsValue::String(n.to_string())); }
                    if let Ok(v) = i.get_property(t, "\0primitive") { if let JsValue::Number(n) = v { return Ok(JsValue::String(n.to_string())); } }
                    Ok(JsValue::String("[object Number]".into()))
                }))));
                d.properties.insert("valueOf".to_string(), PropertyDescriptor::default_data(JsValue::new_native(Arc::new(|i, t, _| {
                    if let JsValue::Number(n) = t { return Ok(JsValue::Number(n)); }
                    if let Ok(v) = i.get_property(t, "\0primitive") { if let JsValue::Number(n) = v { return Ok(JsValue::Number(n)); } }
                    Err(i.throw_error("TypeError", "Number.prototype.valueOf called on non-number"))
                }))));
            }

            // Boolean.prototype
            {
                let mut d = boolean_proto.lock_object_data().unwrap();
                d.properties.insert("toString".to_string(), PropertyDescriptor::default_data(JsValue::new_native(Arc::new(|i, t, _| {
                    if let JsValue::Boolean(b) = t { return Ok(JsValue::String(b.to_string())); }
                    if let Ok(v) = i.get_property(t, "\0primitive") { if let JsValue::Boolean(b) = v { return Ok(JsValue::String(b.to_string())); } }
                    Ok(JsValue::String("[object Boolean]".into()))
                }))));
                d.properties.insert("valueOf".to_string(), PropertyDescriptor::default_data(JsValue::new_native(Arc::new(|i, t, _| {
                    if let JsValue::Boolean(b) = t { return Ok(JsValue::Boolean(b)); }
                    if let Ok(v) = i.get_property(t, "\0primitive") { if let JsValue::Boolean(b) = v { return Ok(JsValue::Boolean(b)); } }
                    Err(i.throw_error("TypeError", "Boolean.prototype.valueOf called on non-boolean"))
                }))));
            }

            let mut global = global_obj.lock_object_data().unwrap();
            global.properties.insert("globalThis".to_string(), PropertyDescriptor::default_data(global_obj.clone()));
            global.properties.insert("NaN".to_string(), PropertyDescriptor::default_data(JsValue::Number(std::f64::NAN)));
            global.properties.insert("Infinity".to_string(), PropertyDescriptor::default_data(JsValue::Number(std::f64::INFINITY)));
            global.properties.insert("undefined".to_string(), PropertyDescriptor::default_data(JsValue::Undefined));

            global.properties.insert("isNaN".to_string(), PropertyDescriptor::default_data(JsValue::new_native(Arc::new(|_, _, args| {
                let v = args.get(0).cloned().unwrap_or(JsValue::Undefined).to_number();
                Ok(JsValue::Boolean(v.is_nan()))
            }))));

            // Object
            let mut octr_props = HashMap::new();
            octr_props.insert("defineProperty".to_string(), PropertyDescriptor::default_data(JsValue::new_native(Arc::new(|i, _, args| {
                let obj = args.get(0).cloned().unwrap_or(JsValue::Undefined);
                let prop = args.get(1).cloned().unwrap_or(JsValue::Undefined).to_property_key();
                let d_obj = args.get(2).cloned().unwrap_or(JsValue::Undefined);
                let mut desc = PropertyDescriptor { value: None, get: None, set: None, writable: Some(true), enumerable: Some(true), configurable: Some(true) };
                if let Ok(v) = i.get_property(d_obj.clone(), "value") { if v != JsValue::Undefined { desc.value = Some(v); } }
                if let Ok(g) = i.get_property(d_obj.clone(), "get") { if g != JsValue::Undefined { desc.get = Some(g); } }
                if let Ok(s) = i.get_property(d_obj, "set") { if s != JsValue::Undefined { desc.set = Some(s); } }
                match obj {
                    JsValue::Object(ref o) => { o.lock().unwrap().properties.insert(prop, desc); }
                    JsValue::Function { ref properties, .. } | JsValue::NativeFunction { ref properties, .. } => { properties.lock().unwrap().insert(prop, desc); }
                    _ => {}
                }
                Ok(obj)
            }))));
            octr_props.insert("getOwnPropertyDescriptor".to_string(), PropertyDescriptor::default_data(JsValue::new_native(Arc::new(|i, _, args| {
                let obj = args.get(0).cloned().unwrap_or(JsValue::Undefined);
                let prop = args.get(1).cloned().unwrap_or(JsValue::Undefined).to_property_key();
                let props = match obj {
                    JsValue::Object(ref o) => Some(o.lock().unwrap().properties.clone()),
                    JsValue::Function { ref properties, .. } | JsValue::NativeFunction { ref properties, .. } => Some(properties.lock().unwrap().clone()),
                    _ => None,
                };
                if let Some(p) = props {
                    if let Some(desc) = p.get(&prop) {
                        let mut res = HashMap::new();
                        if let Some(v) = &desc.value { res.insert("value".into(), PropertyDescriptor::default_data(v.clone())); }
                        res.insert("writable".into(), PropertyDescriptor::default_data(JsValue::Boolean(true)));
                        res.insert("enumerable".into(), PropertyDescriptor::default_data(JsValue::Boolean(true)));
                        res.insert("configurable".into(), PropertyDescriptor::default_data(JsValue::Boolean(true)));
                        return Ok(JsValue::Object(Arc::new(Mutex::new(ObjectData { properties: res, prototype: Some(i.object_proto.clone()), extensible: true }))));
                    }
                }
                Ok(JsValue::Undefined)
            }))));
            octr_props.insert("getPrototypeOf".to_string(), PropertyDescriptor::default_data(JsValue::new_native(Arc::new(|_, _, args| {
                let obj = args.get(0).cloned().unwrap_or(JsValue::Undefined);
                match obj { JsValue::Object(o) => Ok(o.lock().unwrap().prototype.clone().unwrap_or(JsValue::Null)), _ => Ok(JsValue::Null) }
            }))));
            octr_props.insert("create".to_string(), PropertyDescriptor::default_data(JsValue::new_native(Arc::new(|_, _, args| {
                let p = args.get(0).cloned().unwrap_or(JsValue::Null);
                Ok(JsValue::Object(Arc::new(Mutex::new(ObjectData { properties: HashMap::new(), prototype: if p == JsValue::Null { None } else { Some(p) }, extensible: true }))))
            }))));
            global.properties.insert("Object".to_string(), PropertyDescriptor::default_data(JsValue::NativeFunction { 
                func: Arc::new(|_, _, _| Ok(JsValue::Undefined)), 
                properties: Arc::new(Mutex::new(octr_props)), 
                prototype: Some(Box::new(func_proto.clone())) 
            }));

            // Array
            let mut array_ctor_props = HashMap::new();
            array_ctor_props.insert("isArray".to_string(), PropertyDescriptor::default_data(JsValue::new_native(Arc::new(|_, _, args| {
                Ok(JsValue::Boolean(matches!(args.get(0).cloned().unwrap_or(JsValue::Undefined), JsValue::Array { .. })))
            }))));
            let array_proto = JsValue::Object(Arc::new(Mutex::new(ObjectData { properties: HashMap::new(), prototype: Some(object_proto.clone()), extensible: true })));
            interp.array_proto = array_proto.clone();
            {
                let mut ap = array_proto.lock_object_data().unwrap();
                ap.properties.insert("push".to_string(), PropertyDescriptor::default_data(JsValue::new_native(Arc::new(|_, t, args| {
                    if let JsValue::Array { data, .. } = t {
                        let mut d = data.lock().unwrap();
                        for a in args { d.push(a); }
                        Ok(JsValue::Number(d.len() as f64))
                    } else { Ok(JsValue::Undefined) }
                }))));
            }
            global.properties.insert("Array".to_string(), PropertyDescriptor::default_data(JsValue::NativeFunction {
                func: Arc::new(|i, _, args| Ok(JsValue::Array { data: Arc::new(Mutex::new(args)), prototype: Arc::new(Mutex::new(Some(i.array_proto.clone()))) })),
                properties: Arc::new(Mutex::new(array_ctor_props)),
                prototype: Some(Box::new(func_proto.clone())),
            }));

            // Symbol
            let mut sctr_props = HashMap::new();
            sctr_props.insert("toPrimitive".to_string(), PropertyDescriptor::default_data(interp.to_primitive_symbol.clone()));
            global.properties.insert("Symbol".to_string(), PropertyDescriptor::default_data(JsValue::NativeFunction { 
                func: Arc::new(|i, _, args| Ok(i.create_symbol(args.get(0).map(|v| v.to_property_key())))), 
                properties: Arc::new(Mutex::new(sctr_props)), 
                prototype: Some(Box::new(func_proto.clone())) 
            }));

            // Boolean
            let boolean_ctor = JsValue::NativeFunction {
                func: Arc::new(|_, _, args| Ok(JsValue::Boolean(args.get(0).cloned().unwrap_or(JsValue::Undefined).to_boolean()))),
                properties: Arc::new(Mutex::new(HashMap::new())),
                prototype: Some(Box::new(func_proto.clone())),
            };
            if let JsValue::NativeFunction { ref properties, .. } = boolean_ctor {
                properties.lock().unwrap().insert("prototype".into(), PropertyDescriptor::default_data(boolean_proto.clone()));
            }
            global.properties.insert("Boolean".to_string(), PropertyDescriptor::default_data(boolean_ctor));

            // String
            let string_ctor = JsValue::NativeFunction {
                func: Arc::new(|_, _, args| Ok(JsValue::String(args.get(0).cloned().unwrap_or(JsValue::String("".into())).to_string_js()))),
                properties: Arc::new(Mutex::new(HashMap::new())),
                prototype: Some(Box::new(func_proto.clone())),
            };
            if let JsValue::NativeFunction { ref properties, .. } = string_ctor {
                properties.lock().unwrap().insert("prototype".into(), PropertyDescriptor::default_data(string_proto.clone()));
            }
            global.properties.insert("String".to_string(), PropertyDescriptor::default_data(string_ctor));

            // Number
            let number_ctor = JsValue::NativeFunction {
                func: Arc::new(|_, _, args| Ok(JsValue::Number(args.get(0).cloned().unwrap_or(JsValue::Number(0.0)).to_number()))),
                properties: Arc::new(Mutex::new(HashMap::new())),
                prototype: Some(Box::new(func_proto.clone())),
            };
            if let JsValue::NativeFunction { ref properties, .. } = number_ctor {
                properties.lock().unwrap().insert("prototype".into(), PropertyDescriptor::default_data(number_proto.clone()));
            }
            global.properties.insert("Number".to_string(), PropertyDescriptor::default_data(number_ctor));

            // Date
            global.properties.insert("Date".to_string(), PropertyDescriptor::default_data(JsValue::new_native(Arc::new(|_, _, _| {
                Ok(JsValue::String("Mon Apr 20 2026".into())) // Mock
            }))));

            // Error constructors
            let err_proto = JsValue::Object(Arc::new(Mutex::new(ObjectData { properties: HashMap::new(), prototype: Some(object_proto.clone()), extensible: true })));
            let create_err_ctor = |i: &Interpreter, n: &'static str| {
                let mut props = HashMap::new();
                let p = JsValue::Object(Arc::new(Mutex::new(ObjectData { properties: HashMap::new(), prototype: Some(err_proto.clone()), extensible: true })));
                {
                    let mut pd = p.lock_object_data().unwrap();
                    pd.properties.insert("name".into(), PropertyDescriptor::default_data(JsValue::String(n.into())));
                    pd.properties.insert("message".into(), PropertyDescriptor::default_data(JsValue::String("".into())));
                }
                props.insert("prototype".into(), PropertyDescriptor::default_data(p));
                JsValue::NativeFunction {
                    func: Arc::new(move |i, _, args| {
                        let m = args.get(0).cloned().unwrap_or(JsValue::String("".into())).to_property_key();
                        Ok(i.throw_error(n, &m))
                    }),
                    properties: Arc::new(Mutex::new(props)),
                    prototype: Some(Box::new(i.func_proto.clone())),
                }
            };
            global.properties.insert("TypeError".to_string(), PropertyDescriptor::default_data(create_err_ctor(&interp, "TypeError")));
            global.properties.insert("ReferenceError".to_string(), PropertyDescriptor::default_data(create_err_ctor(&interp, "ReferenceError")));
            global.properties.insert("Error".to_string(), PropertyDescriptor::default_data(create_err_ctor(&interp, "Error")));
            global.properties.insert("Test262Error".to_string(), PropertyDescriptor::default_data(create_err_ctor(&interp, "Test262Error")));

            global.properties.insert("print".to_string(), PropertyDescriptor::default_data(JsValue::new_native(Arc::new(|_, _, args| {
                println!("{}", args.iter().map(|v| v.to_string_js()).collect::<Vec<_>>().join(" "));
                Ok(JsValue::Undefined)
            }))));

            // console
            let console_log = JsValue::new_native(Arc::new(|_, _, args| {
                println!("{}", args.iter().map(|v| v.to_string_js()).collect::<Vec<_>>().join(" "));
                Ok(JsValue::Undefined)
            }));
            let console_obj = JsValue::Object(Arc::new(Mutex::new(ObjectData {
                properties: {
                    let mut m = HashMap::new();
                    m.insert("log".into(), PropertyDescriptor::default_data(console_log.clone()));
                    m.insert("warn".into(), PropertyDescriptor::default_data(console_log.clone()));
                    m.insert("error".into(), PropertyDescriptor::default_data(console_log.clone()));
                    m.insert("info".into(), PropertyDescriptor::default_data(console_log));
                    m
                },
                prototype: Some(object_proto.clone()),
                extensible: true,
            })));
            global.properties.insert("console".to_string(), PropertyDescriptor::default_data(console_obj));

            // Map
            let map_proto_val = interp.map_proto.clone();
            {
                let mut mp = map_proto_val.lock_object_data().unwrap();
                mp.properties.insert("set".into(), PropertyDescriptor::default_data(JsValue::new_native(Arc::new(|_, t, args| {
                    if let JsValue::Map(data, _) = &t {
                        let k = args.get(0).cloned().unwrap_or(JsValue::Undefined);
                        let v = args.get(1).cloned().unwrap_or(JsValue::Undefined);
                        data.lock().unwrap().insert(k, v);
                        return Ok(t.clone());
                    }
                    Ok(JsValue::Undefined)
                }))));
                mp.properties.insert("get".into(), PropertyDescriptor::default_data(JsValue::new_native(Arc::new(|_, t, args| {
                    if let JsValue::Map(data, _) = t {
                        let k = args.get(0).cloned().unwrap_or(JsValue::Undefined);
                        return Ok(data.lock().unwrap().get(&k).cloned().unwrap_or(JsValue::Undefined));
                    }
                    Ok(JsValue::Undefined)
                }))));
                mp.properties.insert("has".into(), PropertyDescriptor::default_data(JsValue::new_native(Arc::new(|_, t, args| {
                    if let JsValue::Map(data, _) = t {
                        let k = args.get(0).cloned().unwrap_or(JsValue::Undefined);
                        return Ok(JsValue::Boolean(data.lock().unwrap().contains_key(&k)));
                    }
                    Ok(JsValue::Boolean(false))
                }))));
                mp.properties.insert("delete".into(), PropertyDescriptor::default_data(JsValue::new_native(Arc::new(|_, t, args| {
                    if let JsValue::Map(data, _) = t {
                        let k = args.get(0).cloned().unwrap_or(JsValue::Undefined);
                        return Ok(JsValue::Boolean(data.lock().unwrap().remove(&k).is_some()));
                    }
                    Ok(JsValue::Boolean(false))
                }))));
                mp.properties.insert("clear".into(), PropertyDescriptor::default_data(JsValue::new_native(Arc::new(|_, t, _| {
                    if let JsValue::Map(data, _) = t { data.lock().unwrap().clear(); }
                    Ok(JsValue::Undefined)
                }))));
                mp.properties.insert("forEach".into(), PropertyDescriptor::default_data(JsValue::new_native(Arc::new(|i, t, args| {
                    if let JsValue::Map(data, _) = &t {
                        let cb = args.get(0).cloned().unwrap_or(JsValue::Undefined);
                        let pairs: Vec<_> = data.lock().unwrap().iter().map(|(k,v)| (k.clone(), v.clone())).collect();
                        for (k, v) in pairs { i.call_function(cb.clone(), vec![v, k], JsValue::Undefined)?; }
                    }
                    Ok(JsValue::Undefined)
                }))));
                // size as getter via property
                mp.properties.insert("size".into(), PropertyDescriptor {
                    value: None,
                    get: Some(JsValue::new_native(Arc::new(|_, t, _| {
                        if let JsValue::Map(data, _) = t { return Ok(JsValue::Number(data.lock().unwrap().len() as f64)); }
                        Ok(JsValue::Number(0.0))
                    }))),
                    set: None, writable: None, enumerable: Some(false), configurable: Some(true),
                });
            }
            let map_proto_ref = interp.map_proto.clone();
            global.properties.insert("Map".to_string(), PropertyDescriptor::default_data(JsValue::NativeFunction {
                func: Arc::new(move |i, _, args| {
                    let data = Arc::new(Mutex::new(HashMap::new()));
                    let map = JsValue::Map(data.clone(), Arc::new(Mutex::new(Some(map_proto_ref.clone()))));
                    // optional iterable init
                    if let Some(JsValue::Array { data: arr, .. }) = args.get(0) {
                        for item in arr.lock().unwrap().iter() {
                            if let JsValue::Array { data: pair, .. } = item {
                                let pair = pair.lock().unwrap();
                                let k = pair.get(0).cloned().unwrap_or(JsValue::Undefined);
                                let v = pair.get(1).cloned().unwrap_or(JsValue::Undefined);
                                data.lock().unwrap().insert(k, v);
                            }
                        }
                    }
                    Ok(map)
                }),
                properties: Arc::new(Mutex::new(HashMap::new())),
                prototype: Some(Box::new(func_proto.clone())),
            }));

            // Set
            let set_proto_val = interp.set_proto.clone();
            {
                let mut sp = set_proto_val.lock_object_data().unwrap();
                sp.properties.insert("add".into(), PropertyDescriptor::default_data(JsValue::new_native(Arc::new(|_, t, args| {
                    if let JsValue::Set(data, _) = &t {
                        let v = args.get(0).cloned().unwrap_or(JsValue::Undefined);
                        data.lock().unwrap().insert(v);
                        return Ok(t.clone());
                    }
                    Ok(JsValue::Undefined)
                }))));
                sp.properties.insert("has".into(), PropertyDescriptor::default_data(JsValue::new_native(Arc::new(|_, t, args| {
                    if let JsValue::Set(data, _) = t {
                        let v = args.get(0).cloned().unwrap_or(JsValue::Undefined);
                        return Ok(JsValue::Boolean(data.lock().unwrap().contains(&v)));
                    }
                    Ok(JsValue::Boolean(false))
                }))));
                sp.properties.insert("delete".into(), PropertyDescriptor::default_data(JsValue::new_native(Arc::new(|_, t, args| {
                    if let JsValue::Set(data, _) = t {
                        let v = args.get(0).cloned().unwrap_or(JsValue::Undefined);
                        return Ok(JsValue::Boolean(data.lock().unwrap().remove(&v)));
                    }
                    Ok(JsValue::Boolean(false))
                }))));
                sp.properties.insert("clear".into(), PropertyDescriptor::default_data(JsValue::new_native(Arc::new(|_, t, _| {
                    if let JsValue::Set(data, _) = t { data.lock().unwrap().clear(); }
                    Ok(JsValue::Undefined)
                }))));
                sp.properties.insert("forEach".into(), PropertyDescriptor::default_data(JsValue::new_native(Arc::new(|i, t, args| {
                    if let JsValue::Set(data, _) = &t {
                        let cb = args.get(0).cloned().unwrap_or(JsValue::Undefined);
                        let items: Vec<_> = data.lock().unwrap().iter().cloned().collect();
                        for v in items { i.call_function(cb.clone(), vec![v.clone(), v], JsValue::Undefined)?; }
                    }
                    Ok(JsValue::Undefined)
                }))));
                sp.properties.insert("size".into(), PropertyDescriptor {
                    value: None,
                    get: Some(JsValue::new_native(Arc::new(|_, t, _| {
                        if let JsValue::Set(data, _) = t { return Ok(JsValue::Number(data.lock().unwrap().len() as f64)); }
                        Ok(JsValue::Number(0.0))
                    }))),
                    set: None, writable: None, enumerable: Some(false), configurable: Some(true),
                });
            }
            let set_proto_ref = interp.set_proto.clone();
            global.properties.insert("Set".to_string(), PropertyDescriptor::default_data(JsValue::NativeFunction {
                func: Arc::new(move |_, _, args| {
                    let data = Arc::new(Mutex::new(std::collections::HashSet::new()));
                    let set = JsValue::Set(data.clone(), Arc::new(Mutex::new(Some(set_proto_ref.clone()))));
                    if let Some(JsValue::Array { data: arr, .. }) = args.get(0) {
                        for item in arr.lock().unwrap().iter() { data.lock().unwrap().insert(item.clone()); }
                    }
                    Ok(set)
                }),
                properties: Arc::new(Mutex::new(HashMap::new())),
                prototype: Some(Box::new(func_proto.clone())),
            }));

            // Promise (basic synchronous-style)
            global.properties.insert("Promise".to_string(), PropertyDescriptor::default_data(JsValue::NativeFunction {
                func: Arc::new(|i, _, args| {
                    let executor = args.get(0).cloned().unwrap_or(JsValue::Undefined);
                    let result: Arc<Mutex<Result<JsValue, JsValue>>> = Arc::new(Mutex::new(Ok(JsValue::Undefined)));
                    let result_resolve = result.clone();
                    let result_reject = result.clone();
                    let resolve = JsValue::new_native(Arc::new(move |_, _, args| {
                        *result_resolve.lock().unwrap() = Ok(args.get(0).cloned().unwrap_or(JsValue::Undefined));
                        Ok(JsValue::Undefined)
                    }));
                    let reject = JsValue::new_native(Arc::new(move |_, _, args| {
                        *result_reject.lock().unwrap() = Err(args.get(0).cloned().unwrap_or(JsValue::Undefined));
                        Ok(JsValue::Undefined)
                    }));
                    let _ = i.call_function(executor, vec![resolve, reject], JsValue::Undefined);
                    let settled = result.lock().unwrap().clone();
                    // Build promise object with .then/.catch
                    let promise = JsValue::Object(Arc::new(Mutex::new(ObjectData { properties: HashMap::new(), prototype: Some(i.object_proto.clone()), extensible: true })));
                    let settled_clone = settled.clone();
                    let then_fn = JsValue::new_native(Arc::new(move |i, _, args| {
                        let on_fulfilled = args.get(0).cloned().unwrap_or(JsValue::Undefined);
                        let on_rejected = args.get(1).cloned().unwrap_or(JsValue::Undefined);
                        match &settled_clone {
                            Ok(v) => if on_fulfilled.is_function() { i.call_function(on_fulfilled, vec![v.clone()], JsValue::Undefined) } else { Ok(v.clone()) },
                            Err(e) => if on_rejected.is_function() { i.call_function(on_rejected, vec![e.clone()], JsValue::Undefined) } else { Err(e.clone()) },
                        }
                    }));
                    let settled_clone2 = settled.clone();
                    let catch_fn = JsValue::new_native(Arc::new(move |i, _, args| {
                        let on_rejected = args.get(0).cloned().unwrap_or(JsValue::Undefined);
                        if let Err(e) = &settled_clone2 {
                            if on_rejected.is_function() { return i.call_function(on_rejected, vec![e.clone()], JsValue::Undefined); }
                        }
                        Ok(JsValue::Undefined)
                    }));
                    i.set_property(promise.clone(), "then", then_fn)?;
                    i.set_property(promise.clone(), "catch", catch_fn)?;
                    Ok(promise)
                }),
                properties: Arc::new(Mutex::new({
                    let mut m = HashMap::new();
                    m.insert("resolve".into(), PropertyDescriptor::default_data(JsValue::new_native(Arc::new(|i, _, args| {
                        let v = args.get(0).cloned().unwrap_or(JsValue::Undefined);
                        let promise = JsValue::Object(Arc::new(Mutex::new(ObjectData { properties: HashMap::new(), prototype: Some(i.object_proto.clone()), extensible: true })));
                        let v2 = v.clone();
                        let then_fn = JsValue::new_native(Arc::new(move |i, _, args| {
                            let cb = args.get(0).cloned().unwrap_or(JsValue::Undefined);
                            if cb.is_function() { i.call_function(cb, vec![v2.clone()], JsValue::Undefined) } else { Ok(v2.clone()) }
                        }));
                        i.set_property(promise.clone(), "then", then_fn)?;
                        Ok(promise)
                    }))));
                    m.insert("reject".into(), PropertyDescriptor::default_data(JsValue::new_native(Arc::new(|i, _, args| {
                        let e = args.get(0).cloned().unwrap_or(JsValue::Undefined);
                        let promise = JsValue::Object(Arc::new(Mutex::new(ObjectData { properties: HashMap::new(), prototype: Some(i.object_proto.clone()), extensible: true })));
                        let e2 = e.clone();
                        let catch_fn = JsValue::new_native(Arc::new(move |i, _, args| {
                            let cb = args.get(0).cloned().unwrap_or(JsValue::Undefined);
                            if cb.is_function() { i.call_function(cb, vec![e2.clone()], JsValue::Undefined) } else { Err(e2.clone()) }
                        }));
                        i.set_property(promise.clone(), "catch", catch_fn)?;
                        Ok(promise)
                    }))));
                    m
                })),
                prototype: Some(Box::new(func_proto.clone())),
            }));

            global.properties.insert("eval".to_string(), PropertyDescriptor::default_data(JsValue::new_native(Arc::new(|i, _, args| {
                let c = args.get(0).cloned().unwrap_or(JsValue::Undefined).to_property_key();
                let mut p = Parser::new(Lexer::new(&c));
                match p.parse_program() { Ok(prog) => i.evaluate_program(&prog), Err(e) => Err(i.throw_error("SyntaxError", &e)) }
            }))));
        }
        interp
    }

    pub fn to_primitive(&mut self, val: JsValue, hint: Option<&str>) -> Result<JsValue, JsValue> {
        if !val.is_object() { return Ok(val); }
        let to_prim_sym = self.to_primitive_symbol.clone();
        if let Ok(to_prim) = self.get_property(val.clone(), &to_prim_sym.to_property_key()) {
            if to_prim.is_function() {
                let h = JsValue::String(hint.unwrap_or("default").to_string());
                let res = self.call_function(to_prim, vec![h], val.clone())?;
                if !res.is_object() { return Ok(res); }
                return Err(self.throw_error("TypeError", "Cannot convert object to primitive value"));
            }
        }
        let first = if hint == Some("string") { "toString" } else { "valueOf" };
        let second = if hint == Some("string") { "valueOf" } else { "toString" };
        for m in [first, second] {
            let method = self.get_property(val.clone(), m)?;
            if method.is_function() {
                let res = self.call_function(method, vec![], val.clone())?;
                if !res.is_object() { return Ok(res); }
            }
        }
        Err(self.throw_error("TypeError", "Cannot convert object to primitive value"))
    }

    pub fn parse_bigint_js(&self, s: &str) -> i128 {
        let mut s = s;
        if s.ends_with('n') { s = &s[..s.len() - 1]; }
        if s.starts_with("0x") || s.starts_with("0X") {
            i128::from_str_radix(&s[2..], 16).unwrap_or(0)
        } else if s.starts_with("0o") || s.starts_with("0O") {
            i128::from_str_radix(&s[2..], 8).unwrap_or(0)
        } else if s.starts_with("0b") || s.starts_with("0B") {
            i128::from_str_radix(&s[2..], 2).unwrap_or(0)
        } else {
            s.parse().unwrap_or(0)
        }
    }

    pub fn to_numeric(&mut self, val: JsValue) -> Result<JsValue, JsValue> {
        let p = self.to_primitive(val, Some("number"))?;
        match p { JsValue::BigInt(_) => Ok(p), _ => Ok(JsValue::Number(p.to_number())) }
    }

    pub fn create_symbol(&mut self, description: Option<String>) -> JsValue {
        let id = self.symbol_count; self.symbol_count += 1;
        JsValue::Symbol { id, description }
    }

    pub fn get_property(&mut self, obj: JsValue, name: &str) -> Result<JsValue, JsValue> {
        self.get_property_internal(obj.clone(), name, obj)
    }

    fn get_property_internal(&mut self, obj: JsValue, name: &str, receiver: JsValue) -> Result<JsValue, JsValue> {
        let (props, proto) = match &obj {
            JsValue::Object(o) => { let d = o.lock().unwrap(); (d.properties.clone(), d.prototype.clone()) }
            JsValue::Function { properties, .. } | JsValue::NativeFunction { properties, .. } => { (properties.lock().unwrap().clone(), Some(self.func_proto.clone())) }
            JsValue::Array { data, prototype } => {
                if name == "length" { return Ok(JsValue::Number(data.lock().unwrap().len() as f64)); }
                if let Ok(idx) = name.parse::<usize>() { if let Some(v) = data.lock().unwrap().get(idx) { return Ok(v.clone()); } }
                (HashMap::new(), prototype.lock().unwrap().clone())
            }
            JsValue::String(s) => {
                if name == "length" { return Ok(JsValue::Number(s.chars().count() as f64)); }
                if let Ok(idx) = name.parse::<usize>() {
                    if let Some(c) = s.chars().nth(idx) { return Ok(JsValue::String(c.to_string())); }
                }
                (HashMap::new(), Some(self.string_proto.clone()))
            }
            JsValue::Map(_, proto_ref) => (HashMap::new(), proto_ref.lock().unwrap().clone()),
            JsValue::Set(_, proto_ref) => (HashMap::new(), proto_ref.lock().unwrap().clone()),
            JsValue::Number(_) => (HashMap::new(), Some(self.number_proto.clone())),
            JsValue::Boolean(_) => (HashMap::new(), Some(self.boolean_proto.clone())),
            _ => (HashMap::new(), None),
        };
        if let Some(desc) = props.get(name) {
            if let Some(ref get) = desc.get { return self.call_function(get.clone(), vec![], receiver); }
            return Ok(desc.value.clone().unwrap_or(JsValue::Undefined));
        }
        if let Some(p) = proto { self.get_property_internal(p, name, receiver) }
        else { Ok(JsValue::Undefined) }
    }

    pub fn set_property(&mut self, obj: JsValue, name: &str, val: JsValue) -> Result<(), JsValue> {
        self.set_property_internal(obj.clone(), name, val, obj)
    }

    fn set_property_internal(&mut self, obj: JsValue, name: &str, val: JsValue, receiver: JsValue) -> Result<(), JsValue> {
        match obj {
            JsValue::Object(ref o) => {
                let mut d = o.lock().unwrap();
                if let Some(desc) = d.properties.get_mut(name) {
                    if let Some(ref set) = desc.set { return self.call_function(set.clone(), vec![val], receiver).map(|_| ()); }
                    desc.value = Some(val); return Ok(());
                }
                d.properties.insert(name.to_string(), PropertyDescriptor::default_data(val)); Ok(())
            }
            JsValue::Function { ref properties, .. } | JsValue::NativeFunction { ref properties, .. } => {
                let mut p = properties.lock().unwrap();
                if let Some(desc) = p.get_mut(name) {
                    if let Some(ref set) = desc.set { return self.call_function(set.clone(), vec![val], receiver).map(|_| ()); }
                    desc.value = Some(val); return Ok(());
                }
                p.insert(name.to_string(), PropertyDescriptor::default_data(val)); Ok(())
            }
            _ => Ok(()),
        }
    }

    pub fn throw_error(&mut self, name: &str, message: &str) -> JsValue {
        let mut props = HashMap::new();
        props.insert("name".to_string(), PropertyDescriptor::default_data(JsValue::String(name.to_string())));
        props.insert("message".to_string(), PropertyDescriptor::default_data(JsValue::String(message.to_string())));
        JsValue::Object(Arc::new(Mutex::new(ObjectData { properties: props, prototype: Some(self.object_proto.clone()), extensible: true })))
    }

    pub fn evaluate_program(&mut self, program: &[Statement]) -> Result<JsValue, JsValue> {
        let gt = self.global_obj.clone();
        for s in program { self.hoist_statement(s); }
        self.evaluate_statement_list(program, &gt).into_js_result()
    }

    fn evaluate_statement_list(&mut self, stmts: &[Statement], this_val: &JsValue) -> EvaluationResult {
        let mut last = JsValue::Undefined;
        for s in stmts {
            let res = self.evaluate_statement(s, this_val);
            match res {
                EvaluationResult::Value(v) => last = v,
                EvaluationResult::Empty => {}
                _ => return res,
            }
        }
        EvaluationResult::Value(last)
    }

    fn evaluate_statement(&mut self, stmt: &Statement, this_val: &JsValue) -> EvaluationResult {
        match stmt {
            Statement::ExpressionStatement(e) => match self.evaluate_expression(e, this_val) { Ok(v) => EvaluationResult::Value(v), Err(e) => EvaluationResult::Error(e) },
            Statement::VariableDeclaration { declarations, .. } => {
                for (p, init) in declarations {
                    let val = if let Some(i) = init { match self.evaluate_expression(i, this_val) { Ok(v) => v, Err(e) => return EvaluationResult::Error(e) } } else { JsValue::Undefined };
                    if let Err(e) = self.assign_pattern_internal(p, val, true) { return EvaluationResult::Error(e); }
                }
                EvaluationResult::Empty
            }
            Statement::Block(stmts) => {
                let old = self.environment.clone();
                self.environment = Arc::new(Mutex::new(Environment::new_with_parent(self.environment.clone())));
                for s in stmts { self.hoist_statement(s); }
                let res = self.evaluate_statement_list(stmts, this_val);
                self.environment = old; res
            }
            Statement::IfStatement { condition, consequence, alternative } => {
                let v = match self.evaluate_expression(condition, this_val) { Ok(v) => v, Err(e) => return EvaluationResult::Error(e) };
                if v.to_boolean() { self.evaluate_statement(consequence, this_val) }
                else if let Some(alt) = alternative { self.evaluate_statement(alt, this_val) }
                else { EvaluationResult::Empty }
            }
            Statement::ReturnStatement(v) => {
                let val = if let Some(e) = v { match self.evaluate_expression(e, this_val) { Ok(v) => v, Err(e) => return EvaluationResult::Error(e) } } else { JsValue::Undefined };
                EvaluationResult::Return(val)
            }
            Statement::TryStatement { block, handler, finalizer } => {
                let res = self.evaluate_statement_list(block, this_val);
                let mut final_res = match res {
                    EvaluationResult::Error(ref e) => {
                        if let Some((name, catch_block)) = handler {
                            let old = self.environment.clone();
                            self.environment = Arc::new(Mutex::new(Environment::new_with_parent(self.environment.clone())));
                            let mut names = Vec::new();
                            Self::collect_bound_names_from_pattern(&BindingPattern::Identifier(name.clone()), &mut names);
                            for n in names { self.environment.lock().unwrap().define(n, false, true); }
                            self.assign_pattern_internal(&BindingPattern::Identifier(name.clone()), e.clone(), true).unwrap();
                            let cr = self.evaluate_statement_list(catch_block, this_val);
                            self.environment = old; cr
                        } else { res }
                    }
                    _ => res,
                };
                if let Some(f) = finalizer {
                    let fr = self.evaluate_statement_list(f, this_val);
                    if let EvaluationResult::Error(_) | EvaluationResult::Return(_) = fr { final_res = fr; }
                }
                final_res
            }
            Statement::FunctionDeclaration { name, parameters, rest_parameter, body, is_async, is_generator } => {
                let f = JsValue::Function {
                    parameters: parameters.clone(), rest_parameter: rest_parameter.clone(), body: body.clone(),
                    closure: self.environment.clone(), properties: Arc::new(Mutex::new(HashMap::new())),
                    this_binding: None, prototype: None, is_async: *is_async, is_generator: *is_generator,
                };
                if let Err(e) = self.assign_pattern_internal(&BindingPattern::Identifier(name.clone()), f, true) { return EvaluationResult::Error(e); }
                EvaluationResult::Empty
            }
            Statement::WhileStatement { condition, body } => {
                loop {
                    let cond = match self.evaluate_expression(condition, this_val) { Ok(v) => v, Err(e) => return EvaluationResult::Error(e) };
                    if !cond.to_boolean() { break; }
                    match self.evaluate_statement(body, this_val) {
                        EvaluationResult::Break { label: None, .. } => break,
                        EvaluationResult::Break { label: Some(_), .. } => break,
                        EvaluationResult::Continue { label: None, .. } => continue,
                        EvaluationResult::Error(e) => return EvaluationResult::Error(e),
                        EvaluationResult::Return(v) => return EvaluationResult::Return(v),
                        _ => {}
                    }
                }
                EvaluationResult::Empty
            }
            Statement::DoWhileStatement { body, condition } => {
                loop {
                    match self.evaluate_statement(body, this_val) {
                        EvaluationResult::Break { label: None, .. } => break,
                        EvaluationResult::Break { label: Some(_), .. } => break,
                        EvaluationResult::Continue { label: None, .. } => {}
                        EvaluationResult::Error(e) => return EvaluationResult::Error(e),
                        EvaluationResult::Return(v) => return EvaluationResult::Return(v),
                        _ => {}
                    }
                    let cond = match self.evaluate_expression(condition, this_val) { Ok(v) => v, Err(e) => return EvaluationResult::Error(e) };
                    if !cond.to_boolean() { break; }
                }
                EvaluationResult::Empty
            }
            Statement::ForStatement { init, test, update, body } => {
                let old = self.environment.clone();
                self.environment = Arc::new(Mutex::new(Environment::new_with_parent(self.environment.clone())));
                if let Some(init_stmt) = init {
                    self.hoist_statement(init_stmt);
                    match self.evaluate_statement(init_stmt, this_val) {
                        EvaluationResult::Error(e) => { self.environment = old; return EvaluationResult::Error(e); }
                        _ => {}
                    }
                }
                loop {
                    if let Some(test_expr) = test {
                        let v = match self.evaluate_expression(test_expr, this_val) { Ok(v) => v, Err(e) => { self.environment = old; return EvaluationResult::Error(e); } };
                        if !v.to_boolean() { break; }
                    }
                    match self.evaluate_statement(body, this_val) {
                        EvaluationResult::Break { label: None, .. } => break,
                        EvaluationResult::Break { label: Some(_), .. } => break,
                        EvaluationResult::Continue { label: None, .. } => {}
                        EvaluationResult::Error(e) => { self.environment = old; return EvaluationResult::Error(e); }
                        EvaluationResult::Return(v) => { self.environment = old; return EvaluationResult::Return(v); }
                        _ => {}
                    }
                    if let Some(upd) = update {
                        if let Err(e) = self.evaluate_expression(upd, this_val) { self.environment = old; return EvaluationResult::Error(e); }
                    }
                }
                self.environment = old;
                EvaluationResult::Empty
            }
            Statement::ForOfStatement { left, right, body } => {
                let iterable = match self.evaluate_expression(right, this_val) { Ok(v) => v, Err(e) => return EvaluationResult::Error(e) };
                let items: Vec<JsValue> = match &iterable {
                    JsValue::Array { data, .. } => data.lock().unwrap().clone(),
                    JsValue::String(s) => s.chars().map(|c| JsValue::String(c.to_string())).collect(),
                    _ => {
                        let iter_sym = self.iterator_symbol.to_property_key();
                        let iter_fn = self.get_property(iterable.clone(), &iter_sym).unwrap_or(JsValue::Undefined);
                        if iter_fn.is_function() {
                            let iter = match self.call_function(iter_fn, vec![], iterable) { Ok(v) => v, Err(e) => return EvaluationResult::Error(e) };
                            let mut items = Vec::new();
                            loop {
                                let next_fn = match self.get_property(iter.clone(), "next") { Ok(v) => v, Err(e) => return EvaluationResult::Error(e) };
                                let res = match self.call_function(next_fn, vec![], iter.clone()) { Ok(v) => v, Err(e) => return EvaluationResult::Error(e) };
                                let done = self.get_property(res.clone(), "done").map(|v| v.to_boolean()).unwrap_or(true);
                                if done { break; }
                                items.push(self.get_property(res, "value").unwrap_or(JsValue::Undefined));
                            }
                            items
                        } else { vec![] }
                    }
                };
                for item in items {
                    let old = self.environment.clone();
                    self.environment = Arc::new(Mutex::new(Environment::new_with_parent(self.environment.clone())));
                    // bind loop variable
                    if let Statement::VariableDeclaration { declarations, .. } = left.as_ref() {
                        for (p, _) in declarations {
                            let mut names = Vec::new(); Self::collect_bound_names_from_pattern(p, &mut names);
                            for n in &names { self.environment.lock().unwrap().define(n.clone(), false, true); }
                            if let Err(e) = self.assign_pattern_internal(p, item.clone(), true) { self.environment = old; return EvaluationResult::Error(e); }
                        }
                    }
                    match self.evaluate_statement(body, this_val) {
                        EvaluationResult::Break { label: None, .. } => { self.environment = old; break; }
                        EvaluationResult::Break { label: Some(_), .. } => { self.environment = old; break; }
                        EvaluationResult::Continue { label: None, .. } => { self.environment = old; continue; }
                        EvaluationResult::Error(e) => { self.environment = old; return EvaluationResult::Error(e); }
                        EvaluationResult::Return(v) => { self.environment = old; return EvaluationResult::Return(v); }
                        _ => {}
                    }
                    self.environment = old;
                }
                EvaluationResult::Empty
            }
            Statement::ForInStatement { left, right, body } => {
                let obj = match self.evaluate_expression(right, this_val) { Ok(v) => v, Err(e) => return EvaluationResult::Error(e) };
                let keys = self.own_enumerable_keys(&obj);
                for key in keys {
                    let old = self.environment.clone();
                    self.environment = Arc::new(Mutex::new(Environment::new_with_parent(self.environment.clone())));
                    if let Statement::VariableDeclaration { declarations, .. } = left.as_ref() {
                        for (p, _) in declarations {
                            let mut names = Vec::new(); Self::collect_bound_names_from_pattern(p, &mut names);
                            for n in &names { self.environment.lock().unwrap().define(n.clone(), false, true); }
                            if let Err(e) = self.assign_pattern_internal(p, JsValue::String(key.clone()), true) { self.environment = old; return EvaluationResult::Error(e); }
                        }
                    }
                    match self.evaluate_statement(body, this_val) {
                        EvaluationResult::Break { label: None, .. } => { self.environment = old; break; }
                        EvaluationResult::Break { label: Some(_), .. } => { self.environment = old; break; }
                        EvaluationResult::Continue { label: None, .. } => { self.environment = old; continue; }
                        EvaluationResult::Error(e) => { self.environment = old; return EvaluationResult::Error(e); }
                        EvaluationResult::Return(v) => { self.environment = old; return EvaluationResult::Return(v); }
                        _ => {}
                    }
                    self.environment = old;
                }
                EvaluationResult::Empty
            }
            Statement::SwitchStatement { discriminant, cases } => {
                let disc = match self.evaluate_expression(discriminant, this_val) { Ok(v) => v, Err(e) => return EvaluationResult::Error(e) };
                let mut matched = false;
                let mut default_idx: Option<usize> = None;
                'outer: for (i, (test, stmts)) in cases.iter().enumerate() {
                    if test.is_none() { default_idx = Some(i); continue; }
                    if !matched {
                        let tv = match self.evaluate_expression(test.as_ref().unwrap(), this_val) { Ok(v) => v, Err(e) => return EvaluationResult::Error(e) };
                        if tv == disc { matched = true; }
                    }
                    if matched {
                        for s in stmts {
                            match self.evaluate_statement(s, this_val) {
                                EvaluationResult::Break { label: None, .. } => break 'outer,
                                EvaluationResult::Error(e) => return EvaluationResult::Error(e),
                                EvaluationResult::Return(v) => return EvaluationResult::Return(v),
                                _ => {}
                            }
                        }
                    }
                }
                if !matched {
                    if let Some(di) = default_idx {
                        'outer2: for (_, stmts) in cases.iter().skip(di) {
                            for s in stmts {
                                match self.evaluate_statement(s, this_val) {
                                    EvaluationResult::Break { label: None, .. } => break 'outer2,
                                    EvaluationResult::Error(e) => return EvaluationResult::Error(e),
                                    EvaluationResult::Return(v) => return EvaluationResult::Return(v),
                                    _ => {}
                                }
                            }
                        }
                    }
                }
                EvaluationResult::Empty
            }
            Statement::BreakStatement { label } => EvaluationResult::Break { value: None, label: label.clone() },
            Statement::ContinueStatement { label } => EvaluationResult::Continue { value: None, label: label.clone() },
            Statement::LabeledStatement { body, .. } => self.evaluate_statement(body, this_val),
            Statement::ThrowStatement(e) => {
                match self.evaluate_expression(e, this_val) { Ok(v) => EvaluationResult::Error(v), Err(e) => EvaluationResult::Error(e) }
            }
            Statement::ClassDeclaration { id, super_class, body } => {
                let cls = match self.build_class(id.clone(), super_class.as_deref(), body, this_val) {
                    Ok(v) => v, Err(e) => return EvaluationResult::Error(e),
                };
                let id_clone = id.clone();
                self.environment.lock().unwrap().define(id_clone.clone(), false, true);
                let res = self.environment.lock().unwrap().initialize(&id_clone, cls);
                if let Err(e) = res {
                    return EvaluationResult::Error(self.throw_error("ReferenceError", &e));
                }
                EvaluationResult::Empty
            }
            Statement::EmptyStatement => EvaluationResult::Empty,
            Statement::WithStatement { .. } | Statement::ImportDeclaration { .. } | Statement::ExportDeclaration { .. }
            | Statement::ForAwaitOfStatement { .. } => EvaluationResult::Empty,
        }
    }

    fn evaluate_expression(&mut self, expr: &Expression, this_val: &JsValue) -> Result<JsValue, JsValue> {
        match expr {
            Expression::NumberLiteral(n) => Ok(JsValue::Number(*n)),
            Expression::BigIntLiteral(n) => Ok(JsValue::BigInt(self.parse_bigint_js(n))),
            Expression::StringLiteral(s) => Ok(JsValue::String(s.clone())),
            Expression::BooleanLiteral(b) => Ok(JsValue::Boolean(*b)),
            Expression::NullLiteral => Ok(JsValue::Null),
            Expression::UndefinedLiteral => Ok(JsValue::Undefined),
            Expression::Identifier(n) => { let res = self.environment.lock().unwrap().get(n); res.map_err(|e| self.throw_error("ReferenceError", &e)) }
            Expression::ThisExpression => Ok(this_val.clone()),
            Expression::MemberExpression { object, property, computed } => {
                let ov = self.evaluate_expression(object, this_val)?;
                if ov == JsValue::Null || ov == JsValue::Undefined { return Err(self.throw_error("TypeError", &format!("Cannot read property of {}", ov.to_property_key()))); }
                let pn = if *computed { self.evaluate_expression(property, this_val)?.to_property_key() }
                else { match &**property { Expression::StringLiteral(s) | Expression::Identifier(s) => s.clone(), _ => unreachable!() } };
                self.get_property(ov, &pn)
            }
            Expression::BinaryExpression { operator, left, right } => {
                match operator {
                    BinaryOperator::LogicalAnd => { let l = self.evaluate_expression(left, this_val)?; if l.to_boolean() { self.evaluate_expression(right, this_val) } else { Ok(l) } }
                    BinaryOperator::LogicalOr => { let l = self.evaluate_expression(left, this_val)?; if l.to_boolean() { Ok(l) } else { self.evaluate_expression(right, this_val) } }
                    BinaryOperator::NullishCoalescing => { let l = self.evaluate_expression(left, this_val)?; if l == JsValue::Null || l == JsValue::Undefined { self.evaluate_expression(right, this_val) } else { Ok(l) } }
                    BinaryOperator::Instanceof => {
                        let l = self.evaluate_expression(left, this_val)?;
                        let r = self.evaluate_expression(right, this_val)?;
                        if !r.is_function() { return Err(self.throw_error("TypeError", "Right-hand side of 'instanceof' is not callable")); }
                        let target_proto = self.get_property(r, "prototype")?;
                        let mut current = l;
                        while let JsValue::Object(o) = current {
                            let p = o.lock().unwrap().prototype.clone().unwrap_or(JsValue::Null);
                            if p == target_proto { return Ok(JsValue::Boolean(true)); }
                            current = p;
                        }
                        Ok(JsValue::Boolean(false))
                    }
                    _ => {
                        let l = self.evaluate_expression(left, this_val)?;
                        let r = self.evaluate_expression(right, this_val)?;
                        match operator {
                            BinaryOperator::Add => {
                                let lp = self.to_primitive(l, None)?; let rp = self.to_primitive(r, None)?;
                                if matches!(lp, JsValue::String(_)) || matches!(rp, JsValue::String(_)) { return Ok(JsValue::String(lp.to_property_key() + &rp.to_property_key())); }
                                let ln = self.to_numeric(lp)?; let rn = self.to_numeric(rp)?;
                                match (ln, rn) {
                                    (JsValue::Number(a), JsValue::Number(b)) => Ok(JsValue::Number(a + b)),
                                    (JsValue::BigInt(a), JsValue::BigInt(b)) => Ok(JsValue::BigInt(a + b)),
                                    _ => Err(self.throw_error("TypeError", "Cannot mix BigInt and other types")),
                                }
                            }
                            BinaryOperator::Subtract => {
                                let ln = self.to_numeric(l)?; let rn = self.to_numeric(r)?;
                                match (ln, rn) {
                                    (JsValue::Number(a), JsValue::Number(b)) => Ok(JsValue::Number(a - b)),
                                    (JsValue::BigInt(a), JsValue::BigInt(b)) => Ok(JsValue::BigInt(a - b)),
                                    _ => Err(self.throw_error("TypeError", "Cannot mix BigInt and other types")),
                                }
                            }
                            BinaryOperator::Equals => Ok(JsValue::Boolean(self.abstract_equals(l, r))),
                            BinaryOperator::StrictEquals => Ok(JsValue::Boolean(l == r)),
                            BinaryOperator::NotEquals => Ok(JsValue::Boolean(!self.abstract_equals(l, r))),
                            BinaryOperator::StrictNotEquals => Ok(JsValue::Boolean(l != r)),
                            BinaryOperator::LessThan => {
                                let lp = self.to_primitive(l, Some("number"))?; let rp = self.to_primitive(r, Some("number"))?;
                                if let (JsValue::String(a), JsValue::String(b)) = (&lp, &rp) { return Ok(JsValue::Boolean(a < b)); }
                                let ln = self.to_numeric(lp)?; let rn = self.to_numeric(rp)?;
                                match (ln, rn) { (JsValue::Number(a), JsValue::Number(b)) => Ok(JsValue::Boolean(a < b)), (JsValue::BigInt(a), JsValue::BigInt(b)) => Ok(JsValue::Boolean(a < b)), _ => Err(self.throw_error("TypeError", "Cannot mix BigInt and other types")) }
                            }
                            BinaryOperator::GreaterThan => {
                                let lp = self.to_primitive(l, Some("number"))?; let rp = self.to_primitive(r, Some("number"))?;
                                if let (JsValue::String(a), JsValue::String(b)) = (&lp, &rp) { return Ok(JsValue::Boolean(a > b)); }
                                let ln = self.to_numeric(lp)?; let rn = self.to_numeric(rp)?;
                                match (ln, rn) { (JsValue::Number(a), JsValue::Number(b)) => Ok(JsValue::Boolean(a > b)), (JsValue::BigInt(a), JsValue::BigInt(b)) => Ok(JsValue::Boolean(a > b)), _ => Err(self.throw_error("TypeError", "Cannot mix BigInt and other types")) }
                            }
                            BinaryOperator::LessThanOrEqual => {
                                let lp = self.to_primitive(l, Some("number"))?; let rp = self.to_primitive(r, Some("number"))?;
                                if let (JsValue::String(a), JsValue::String(b)) = (&lp, &rp) { return Ok(JsValue::Boolean(a <= b)); }
                                let ln = self.to_numeric(lp)?; let rn = self.to_numeric(rp)?;
                                match (ln, rn) { (JsValue::Number(a), JsValue::Number(b)) => Ok(JsValue::Boolean(a <= b)), (JsValue::BigInt(a), JsValue::BigInt(b)) => Ok(JsValue::Boolean(a <= b)), _ => Err(self.throw_error("TypeError", "Cannot mix BigInt and other types")) }
                            }
                            BinaryOperator::GreaterThanOrEqual => {
                                let lp = self.to_primitive(l, Some("number"))?; let rp = self.to_primitive(r, Some("number"))?;
                                if let (JsValue::String(a), JsValue::String(b)) = (&lp, &rp) { return Ok(JsValue::Boolean(a >= b)); }
                                let ln = self.to_numeric(lp)?; let rn = self.to_numeric(rp)?;
                                match (ln, rn) { (JsValue::Number(a), JsValue::Number(b)) => Ok(JsValue::Boolean(a >= b)), (JsValue::BigInt(a), JsValue::BigInt(b)) => Ok(JsValue::Boolean(a >= b)), _ => Err(self.throw_error("TypeError", "Cannot mix BigInt and other types")) }
                            }
                            BinaryOperator::Multiply => {
                                let ln = self.to_numeric(l)?; let rn = self.to_numeric(r)?;
                                match (ln, rn) { (JsValue::Number(a), JsValue::Number(b)) => Ok(JsValue::Number(a * b)), (JsValue::BigInt(a), JsValue::BigInt(b)) => Ok(JsValue::BigInt(a * b)), _ => Err(self.throw_error("TypeError", "Cannot mix BigInt and other types")) }
                            }
                            BinaryOperator::Divide => {
                                let ln = self.to_numeric(l)?; let rn = self.to_numeric(r)?;
                                match (ln, rn) { (JsValue::Number(a), JsValue::Number(b)) => Ok(JsValue::Number(a / b)), (JsValue::BigInt(a), JsValue::BigInt(b)) => { if b == 0 { return Err(self.throw_error("RangeError", "Division by zero")); } Ok(JsValue::BigInt(a / b)) }, _ => Err(self.throw_error("TypeError", "Cannot mix BigInt and other types")) }
                            }
                            BinaryOperator::Modulo => {
                                let ln = self.to_numeric(l)?; let rn = self.to_numeric(r)?;
                                match (ln, rn) { (JsValue::Number(a), JsValue::Number(b)) => Ok(JsValue::Number(a % b)), (JsValue::BigInt(a), JsValue::BigInt(b)) => { if b == 0 { return Err(self.throw_error("RangeError", "Division by zero")); } Ok(JsValue::BigInt(a % b)) }, _ => Err(self.throw_error("TypeError", "Cannot mix BigInt and other types")) }
                            }
                            BinaryOperator::Exponentiate => {
                                let ln = self.to_numeric(l)?; let rn = self.to_numeric(r)?;
                                match (ln, rn) { (JsValue::Number(a), JsValue::Number(b)) => Ok(JsValue::Number(a.powf(b))), (JsValue::BigInt(a), JsValue::BigInt(b)) => Ok(JsValue::BigInt(a.pow(b as u32))), _ => Err(self.throw_error("TypeError", "Cannot mix BigInt and other types")) }
                            }
                            BinaryOperator::BitwiseAnd => { let a = l.to_number() as i32; let b = r.to_number() as i32; Ok(JsValue::Number((a & b) as f64)) }
                            BinaryOperator::BitwiseOr  => { let a = l.to_number() as i32; let b = r.to_number() as i32; Ok(JsValue::Number((a | b) as f64)) }
                            BinaryOperator::BitwiseXor => { let a = l.to_number() as i32; let b = r.to_number() as i32; Ok(JsValue::Number((a ^ b) as f64)) }
                            BinaryOperator::LeftShift  => { let a = l.to_number() as i32; let b = (r.to_number() as u32) & 0x1f; Ok(JsValue::Number((a << b) as f64)) }
                            BinaryOperator::RightShift => { let a = l.to_number() as i32; let b = (r.to_number() as u32) & 0x1f; Ok(JsValue::Number((a >> b) as f64)) }
                            BinaryOperator::UnsignedRightShift => { let a = l.to_number() as u32; let b = (r.to_number() as u32) & 0x1f; Ok(JsValue::Number((a >> b) as f64)) }
                            BinaryOperator::In => {
                                let key = l.to_property_key();
                                let found = self.get_property(r, &key).map(|v| v != JsValue::Undefined).unwrap_or(false);
                                Ok(JsValue::Boolean(found))
                            }
                            _ => Ok(JsValue::Undefined),
                        }
                    }
                }
            }
            Expression::CallExpression { callee, arguments } => {
                let mut args = Vec::new();
                // evaluate args first (but handle spread)
                for a in arguments {
                    match a {
                        Expression::SpreadElement { argument } => {
                            let v = self.evaluate_expression(argument, this_val)?;
                            match v { JsValue::Array { data, .. } => args.extend(data.lock().unwrap().clone()), _ => args.push(v) }
                        }
                        _ => args.push(self.evaluate_expression(a, this_val)?),
                    }
                }
                match callee.as_ref() {
                    Expression::Super => {
                        // super() call - call parent constructor with current this
                        let proto = match this_val {
                            JsValue::Object(o) => o.lock().unwrap().prototype.clone(),
                            _ => None,
                        };
                        let super_ctor = if let Some(p) = proto {
                            self.get_property(p, "\0super_ctor").unwrap_or(JsValue::Undefined)
                        } else { JsValue::Undefined };
                        if super_ctor == JsValue::Undefined {
                            return Err(self.throw_error("TypeError", "super() called but no super constructor found"));
                        }
                        self.call_function(super_ctor, args, this_val.clone())
                    }
                    Expression::MemberExpression { object, property, computed } => {
                        let (ov, pn, call_this) = if matches!(object.as_ref(), Expression::Super) {
                            // super.method() - find the current method's [[HomeObject]], then look up its prototype
                            // We need to find the currently executing function's home_object
                            // As a heuristic: look up the method name on this_val's prototype chain to find home_object
                            let pn = if *computed { self.evaluate_expression(property, this_val)?.to_property_key() }
                            else { match property.as_ref() { Expression::Identifier(s) | Expression::StringLiteral(s) => s.clone(), _ => unreachable!() } };
                            // Find the method on this_val's prototype to get its home_object
                            let this_proto = match this_val {
                                JsValue::Object(o) => o.lock().unwrap().prototype.clone().unwrap_or(JsValue::Undefined),
                                _ => JsValue::Undefined,
                            };
                            // Get the method from this_proto to find its home_object
                            let method_on_this = self.get_property(this_proto.clone(), &pn).unwrap_or(JsValue::Undefined);
                            let home_obj = self.get_property(method_on_this, "\0home_object").unwrap_or(JsValue::Undefined);
                            // super proto = home_object's prototype
                            let super_proto = match &home_obj {
                                JsValue::Object(o) => o.lock().unwrap().prototype.clone().unwrap_or(JsValue::Undefined),
                                _ => this_proto,
                            };
                            (super_proto, pn, this_val.clone())
                        } else {
                            let ov = self.evaluate_expression(object, this_val)?;
                            if ov == JsValue::Null || ov == JsValue::Undefined { return Err(self.throw_error("TypeError", &format!("Cannot read property of {}", ov.to_property_key()))); }
                            let pn = if *computed { self.evaluate_expression(property, this_val)?.to_property_key() }
                            else { match property.as_ref() { Expression::Identifier(s) | Expression::StringLiteral(s) => s.clone(), _ => unreachable!() } };
                            let ct = ov.clone();
                            (ov, pn, ct)
                        };
                        let f = self.get_property(ov.clone(), &pn)?;
                        if !f.is_function() {
                            return Err(self.throw_error("TypeError", &format!("{} is not a function", pn)));
                        }
                        self.call_function(f, args, call_this)
                    }
                    _ => {
                        let f = self.evaluate_expression(callee, this_val)?;
                        if !f.is_function() { return Err(self.throw_error("TypeError", &format!("{} is not a function", f.to_string_js()))); }
                        self.call_function(f, args, JsValue::Undefined)
                    }
                }
            }
            Expression::NewExpression { callee, arguments } => {
                let f = self.evaluate_expression(callee, this_val)?;
                let mut args = Vec::new(); for a in arguments { args.push(self.evaluate_expression(a, this_val)?); }
                self.construct(f.clone(), args, f)
            }
            Expression::AssignmentExpression { left, right } => {
                let rv = self.evaluate_expression(right, this_val)?;
                match &**left {
                    Expression::Identifier(n) => {
                        // try assign first, if not found define as global
                        let res = self.environment.lock().unwrap().assign(n, rv.clone());
                        if res.is_err() {
                            // implicit global
                            self.set_property(self.global_obj.clone(), n, rv.clone())?;
                        }
                    }
                    Expression::MemberExpression { object, property, computed } => {
                        let ov = self.evaluate_expression(object, this_val)?;
                        let pn = if *computed { self.evaluate_expression(property, this_val)?.to_property_key() }
                        else { match &**property { Expression::StringLiteral(s) | Expression::Identifier(s) => s.clone(), _ => unreachable!() } };
                        self.set_property(ov, &pn, rv.clone())?;
                    }
                    Expression::ArrayLiteral { elements } => {
                        // destructuring assignment: [a, b] = rv
                        let pat = self.expr_to_binding_pattern(left)?;
                        self.assign_pattern_internal(&pat, rv.clone(), false)?;
                    }
                    Expression::ObjectLiteral { .. } => {
                        let pat = self.expr_to_binding_pattern(left)?;
                        self.assign_pattern_internal(&pat, rv.clone(), false)?;
                    }
                    _ => return Err(self.throw_error("ReferenceError", "Invalid LHS")),
                }
                Ok(rv)
            }
            Expression::UnaryExpression { operator, argument } => {
                let v = self.evaluate_expression(argument, this_val)?;
                match operator {
                    UnaryOperator::Not => Ok(JsValue::Boolean(!v.to_boolean())),
                    UnaryOperator::Plus => {
                        if matches!(v, JsValue::BigInt(_)) { return Err(self.throw_error("TypeError", "Cannot convert BigInt to Number")); }
                        Ok(JsValue::Number(v.to_number()))
                    },
                    UnaryOperator::Minus => {
                        match v {
                            JsValue::BigInt(n) => Ok(JsValue::BigInt(-n)),
                            _ => Ok(JsValue::Number(-v.to_number())),
                        }
                    },
                    UnaryOperator::Typeof => Ok(JsValue::String(v.typeof_js())),
                    UnaryOperator::BitwiseNot => Ok(JsValue::Number(!(v.to_number() as i32) as f64)),
                    UnaryOperator::Void => Ok(JsValue::Undefined),
                    UnaryOperator::Delete => {
                        // delete obj.prop - already evaluated argument, just return true
                        Ok(JsValue::Boolean(true))
                    }
                }
            }
            Expression::FunctionExpression { parameters, rest_parameter, body, is_async, is_generator, .. } => {
                Ok(JsValue::Function {
                    parameters: parameters.clone(),
                    rest_parameter: rest_parameter.clone(),
                    body: body.clone(),
                    closure: self.environment.clone(),
                    properties: Arc::new(Mutex::new(HashMap::new())),
                    this_binding: None,
                    prototype: None,
                    is_async: *is_async,
                    is_generator: *is_generator,
                })
            }
            Expression::ArrowFunctionExpression { parameters, rest_parameter, body, is_async } => {
                Ok(JsValue::Function {
                    parameters: parameters.clone(),
                    rest_parameter: rest_parameter.clone(),
                    body: match body.as_ref() {
                        ArrowFunctionBody::Block(stmts) => stmts.clone(),
                        ArrowFunctionBody::Expression(e) => vec![Statement::ReturnStatement(Some(e.clone()))],
                    },
                    closure: self.environment.clone(),
                    properties: Arc::new(Mutex::new(HashMap::new())),
                    this_binding: Some(Box::new(this_val.clone())),
                    prototype: None,
                    is_async: *is_async,
                    is_generator: false,
                })
            }
            Expression::TemplateLiteral { quasis, expressions } => {
                let mut result = String::new();
                for (i, q) in quasis.iter().enumerate() {
                    result.push_str(q);
                    if i < expressions.len() {
                        let v = self.evaluate_expression(&expressions[i], this_val)?;
                        result.push_str(&v.to_string_js());
                    }
                }
                Ok(JsValue::String(result))
            }
            Expression::ObjectLiteral { properties } => {
                let obj = JsValue::Object(Arc::new(Mutex::new(ObjectData {
                    properties: HashMap::new(),
                    prototype: Some(self.object_proto.clone()),
                    extensible: true,
                })));
                for prop in properties {
                    match prop {
                        ObjectLiteralElement::Property { key, value } | ObjectLiteralElement::AssignmentProperty { key, value } => {
                            let k = match key {
                                Expression::StringLiteral(s) | Expression::Identifier(s) => s.clone(),
                                Expression::NumberLiteral(n) => n.to_string(),
                                _ => self.evaluate_expression(key, this_val)?.to_property_key(),
                            };
                            let v = self.evaluate_expression(value, this_val)?;
                            self.set_property(obj.clone(), &k, v)?;
                        }
                        ObjectLiteralElement::Spread(e) => {
                            let src = self.evaluate_expression(e, this_val)?;
                            let keys = self.own_enumerable_keys(&src);
                            for k in keys {
                                let v = self.get_property(src.clone(), &k)?;
                                self.set_property(obj.clone(), &k, v)?;
                            }
                        }
                    }
                }
                Ok(obj)
            }
            Expression::ArrayLiteral { elements } => {
                let mut items = Vec::new();
                for elem in elements {
                    match elem {
                        Expression::SpreadElement { argument } => {
                            let v = self.evaluate_expression(argument, this_val)?;
                            match v {
                                JsValue::Array { data, .. } => items.extend(data.lock().unwrap().clone()),
                                _ => {
                                    let iter_sym = self.iterator_symbol.to_property_key();
                                    let iter_fn = self.get_property(v.clone(), &iter_sym).unwrap_or(JsValue::Undefined);
                                    if iter_fn.is_function() {
                                        let iter = self.call_function(iter_fn, vec![], v)?;
                                        loop {
                                            let next_fn = self.get_property(iter.clone(), "next")?;
                                            let res = self.call_function(next_fn, vec![], iter.clone())?;
                                            if self.get_property(res.clone(), "done")?.to_boolean() { break; }
                                            items.push(self.get_property(res, "value")?);
                                        }
                                    }
                                }
                            }
                        }
                        _ => items.push(self.evaluate_expression(elem, this_val)?),
                    }
                }
                Ok(JsValue::Array { data: Arc::new(Mutex::new(items)), prototype: Arc::new(Mutex::new(Some(self.array_proto.clone()))) })
            }
            Expression::UpdateExpression { operator, argument, prefix } => {
                let old_val = match argument.as_ref() {
                    Expression::Identifier(n) => {
                        let res = self.environment.lock().unwrap().get(n);
                        res.map_err(|e| self.throw_error("ReferenceError", &e))?
                    }
                    Expression::MemberExpression { object, property, computed } => {
                        let ov = self.evaluate_expression(object, this_val)?;
                        let pn = if *computed { self.evaluate_expression(property, this_val)?.to_property_key() }
                        else { match property.as_ref() { Expression::Identifier(s) | Expression::StringLiteral(s) => s.clone(), _ => unreachable!() } };
                        self.get_property(ov, &pn)?
                    }
                    _ => return Err(self.throw_error("ReferenceError", "Invalid update target")),
                };
                let n = old_val.to_number();
                let new_val = JsValue::Number(match operator { UpdateOperator::Increment => n + 1.0, UpdateOperator::Decrement => n - 1.0 });
                match argument.as_ref() {
                    Expression::Identifier(name) => {
                        let res = self.environment.lock().unwrap().assign(name, new_val.clone());
                        res.map_err(|e| self.throw_error("ReferenceError", &e))?;
                    }
                    Expression::MemberExpression { object, property, computed } => {
                        let ov = self.evaluate_expression(object, this_val)?;
                        let pn = if *computed { self.evaluate_expression(property, this_val)?.to_property_key() }
                        else { match property.as_ref() { Expression::Identifier(s) | Expression::StringLiteral(s) => s.clone(), _ => unreachable!() } };
                        self.set_property(ov, &pn, new_val.clone())?;
                    }
                    _ => {}
                }
                Ok(if *prefix { new_val } else { old_val })
            }
            Expression::ConditionalExpression { test, consequent, alternate } => {
                let t = self.evaluate_expression(test, this_val)?;
                if t.to_boolean() { self.evaluate_expression(consequent, this_val) } else { self.evaluate_expression(alternate, this_val) }
            }
            Expression::SequenceExpression { expressions } => {
                let mut last = JsValue::Undefined;
                for e in expressions { last = self.evaluate_expression(e, this_val)?; }
                Ok(last)
            }
            Expression::ParenthesizedExpression(e) => self.evaluate_expression(e, this_val),
            Expression::SpreadElement { argument } => self.evaluate_expression(argument, this_val),
            Expression::Super => Ok(this_val.clone()),
            Expression::RegExpLiteral { pattern, flags } => {
                match regress::Regex::with_flags(pattern, flags.as_str()) {
                    Ok(re) => Ok(JsValue::RegExp(Arc::new(re), pattern.clone(), flags.clone(), Arc::new(Mutex::new(0)))),
                    Err(_) => Err(self.throw_error("SyntaxError", &format!("Invalid regex: /{}/{}", pattern, flags))),
                }
            }
            _ => Ok(JsValue::Undefined),
        }
    }

    pub fn call_function(&mut self, func: JsValue, args: Vec<JsValue>, this_binding: JsValue) -> Result<JsValue, JsValue> {
        match func {
            JsValue::NativeFunction { func, .. } => func(self, this_binding, args),
            JsValue::Function { parameters, rest_parameter, body, closure, this_binding: lexical_this, .. } => {
                let effective_this = if let Some(lt) = lexical_this { *lt } else { this_binding };
                let old = self.environment.clone();
                self.environment = Arc::new(Mutex::new(Environment::new_with_parent(closure)));
                // arguments object
                let mut arg_props = HashMap::new();
                for (i, arg) in args.iter().enumerate() { arg_props.insert(i.to_string(), PropertyDescriptor::default_data(arg.clone())); }
                arg_props.insert("length".to_string(), PropertyDescriptor::default_data(JsValue::Number(args.len() as f64)));
                let args_obj = JsValue::Object(Arc::new(Mutex::new(ObjectData { properties: arg_props, prototype: Some(self.object_proto.clone()), extensible: true })));
                self.environment.lock().unwrap().define("arguments".into(), false, true);
                self.environment.lock().unwrap().assign("arguments", args_obj).unwrap();

                for (i, p) in parameters.iter().enumerate() {
                    let raw = args.get(i).cloned().unwrap_or(JsValue::Undefined);
                    let mut names = Vec::new(); Self::collect_bound_names_from_pattern(p, &mut names);
                    for n in &names { self.environment.lock().unwrap().define(n.clone(), false, true); }
                    if let Err(e) = self.assign_pattern_internal(p, raw, true) { self.environment = old; return Err(e); }
                }
                if let Some(rest_pat) = &rest_parameter {
                    let rest_items = if parameters.len() < args.len() { args[parameters.len()..].to_vec() } else { vec![] };
                    let rest_arr = JsValue::Array { data: Arc::new(Mutex::new(rest_items)), prototype: Arc::new(Mutex::new(Some(self.array_proto.clone()))) };
                    let mut names = Vec::new(); Self::collect_bound_names_from_pattern(rest_pat, &mut names);
                    for n in &names { self.environment.lock().unwrap().define(n.clone(), false, true); }
                    if let Err(e) = self.assign_pattern_internal(rest_pat, rest_arr, true) { self.environment = old; return Err(e); }
                }
                for s in &body { self.hoist_statement(s); }
                let res = self.evaluate_statement_list(&body, &effective_this);
                self.environment = old;
                match res { EvaluationResult::Return(v) | EvaluationResult::Value(v) => Ok(v), EvaluationResult::Error(e) => Err(e), _ => Ok(JsValue::Undefined) }
            }
            _ => Err(self.throw_error("TypeError", &format!("{:?} is not a function", func))),
        }
    }

    fn own_enumerable_keys(&self, val: &JsValue) -> Vec<String> {
        match val {
            JsValue::Object(o) => o.lock().unwrap().properties.iter()
                .filter(|(k, d)| !k.starts_with('\0') && d.enumerable.unwrap_or(true))
                .map(|(k, _)| k.clone()).collect(),
            JsValue::Array { data, .. } => (0..data.lock().unwrap().len()).map(|i| i.to_string()).collect(),
            JsValue::Function { properties, .. } | JsValue::NativeFunction { properties, .. } =>
                properties.lock().unwrap().iter().filter(|(k, d)| !k.starts_with('\0') && d.enumerable.unwrap_or(true)).map(|(k, _)| k.clone()).collect(),
            _ => vec![],
        }
    }

    fn abstract_equals(&mut self, l: JsValue, r: JsValue) -> bool {
        match (&l, &r) {
            (JsValue::Null, JsValue::Null) | (JsValue::Undefined, JsValue::Undefined) => true,
            (JsValue::Null, JsValue::Undefined) | (JsValue::Undefined, JsValue::Null) => true,
            (JsValue::Number(a), JsValue::Number(b)) => a == b,
            (JsValue::String(a), JsValue::String(b)) => a == b,
            (JsValue::Boolean(a), JsValue::Boolean(b)) => a == b,
            (JsValue::Number(_), JsValue::String(_)) => { let rn = r.to_number(); self.abstract_equals(l, JsValue::Number(rn)) }
            (JsValue::String(_), JsValue::Number(_)) => { let ln = l.to_number(); self.abstract_equals(JsValue::Number(ln), r) }
            (JsValue::Boolean(_), _) => { let ln = l.to_number(); self.abstract_equals(JsValue::Number(ln), r) }
            (_, JsValue::Boolean(_)) => { let rn = r.to_number(); self.abstract_equals(l, JsValue::Number(rn)) }
            _ => l == r,
        }
    }

    fn build_class(&mut self, name: String, super_class_expr: Option<&Expression>, body: &[ClassElement], this_val: &JsValue) -> Result<JsValue, JsValue> {
        let super_val = if let Some(sc) = super_class_expr {
            Some(self.evaluate_expression(sc, this_val)?)
        } else { None };

        let super_proto = if let Some(ref sv) = super_val {
            self.get_property(sv.clone(), "prototype").ok()
        } else { None };

        // Build prototype object
        let proto = JsValue::Object(Arc::new(Mutex::new(ObjectData {
            properties: HashMap::new(),
            prototype: super_proto.clone().or(Some(self.object_proto.clone())),
            extensible: true,
        })));

        // Find constructor
        let ctor_elem = body.iter().find(|e| e.kind == ClassElementKind::Constructor);

        let cls_name = name.clone();
        let ctor_func: JsValue = if let Some(ctor) = ctor_elem {
            if let Expression::FunctionExpression { parameters, rest_parameter, body: fbody, .. } = &ctor.value {
                JsValue::Function {
                    parameters: parameters.clone(),
                    rest_parameter: rest_parameter.clone(),
                    body: fbody.clone(),
                    closure: self.environment.clone(),
                    properties: Arc::new(Mutex::new(HashMap::new())),
                    this_binding: None,
                    prototype: Some(Box::new(proto.clone())),
                    is_async: false,
                    is_generator: false,
                }
            } else { JsValue::Undefined }
        } else if let Some(ref sv) = super_val {
            // default constructor: constructor(...args) { super(...args); }
            let sv_clone = sv.clone();
            JsValue::NativeFunction {
                func: Arc::new(move |i, this, args| {
                    i.call_function(sv_clone.clone(), args, this)
                }),
                properties: Arc::new(Mutex::new(HashMap::new())),
                prototype: Some(Box::new(proto.clone())),
            }
        } else {
            JsValue::NativeFunction {
                func: Arc::new(|_, this, _| Ok(this)),
                properties: Arc::new(Mutex::new(HashMap::new())),
                prototype: Some(Box::new(proto.clone())),
            }
        };

        // Set constructor.prototype
        self.set_property(ctor_func.clone(), "prototype", proto.clone())?;
        self.set_property(ctor_func.clone(), "name", JsValue::String(cls_name))?;

        // Set prototype.constructor
        self.set_property(proto.clone(), "constructor", ctor_func.clone())?;

        // If super, set up super constructor reference on prototype
        if let Some(ref sv) = super_val {
            self.set_property(proto.clone(), "\0super_ctor", sv.clone())?;
        }

        // Add methods to prototype
        for elem in body {
            if elem.kind == ClassElementKind::Constructor { continue; }
            let key = match &elem.key {
                Expression::StringLiteral(s) | Expression::Identifier(s) => s.clone(),
                Expression::NumberLiteral(n) => n.to_string(),
                _ => self.evaluate_expression(&elem.key, this_val)?.to_property_key(),
            };
            let mut method_val = self.evaluate_expression(&elem.value, this_val)?;
            // Set [[HomeObject]] on method so super works
            if !elem.is_static {
                self.set_property(method_val.clone(), "\0home_object", proto.clone())?;
            }
            if elem.is_static {
                self.set_property(ctor_func.clone(), &key, method_val)?;
            } else {
                match elem.kind {
                    ClassElementKind::Get => {
                        let desc = PropertyDescriptor { value: None, get: Some(method_val), set: None, writable: None, enumerable: Some(false), configurable: Some(true) };
                        if let JsValue::Object(ref o) = proto { o.lock().unwrap().properties.insert(key, desc); }
                    }
                    ClassElementKind::Set => {
                        let desc = PropertyDescriptor { value: None, get: None, set: Some(method_val), writable: None, enumerable: Some(false), configurable: Some(true) };
                        if let JsValue::Object(ref o) = proto { o.lock().unwrap().properties.insert(key, desc); }
                    }
                    _ => { self.set_property(proto.clone(), &key, method_val)?; }
                }
            }
        }

        Ok(ctor_func)
    }

    pub fn cleanup_after_test(&mut self) {
        fn clear_value(v: &JsValue) {
            match v {
                JsValue::Object(o) => { o.lock().unwrap().properties.clear(); }
                JsValue::Function { properties, .. } | JsValue::NativeFunction { properties, .. } => { properties.lock().unwrap().clear(); }
                _ => {}
            }
        }
        clear_value(&self.global_obj);
    }

    fn hoist_statement(&mut self, stmt: &Statement) {
        match stmt {
            Statement::VariableDeclaration { declarations, token_kind, .. } => {
                let is_lexical = matches!(token_kind, Token::Let | Token::Const);
                for (p, _) in declarations {
                    let mut names = Vec::new(); Self::collect_bound_names_from_pattern(p, &mut names);
                    for n in names { if is_lexical { self.environment.lock().unwrap().define(n, false, false); } else { self.environment.lock().unwrap().define(n, false, true); } }
                }
            }
            Statement::FunctionDeclaration { name, .. } => { self.environment.lock().unwrap().define(name.clone(), false, true); }
            Statement::ClassDeclaration { id, .. } => { self.environment.lock().unwrap().define(id.clone(), false, false); }
            _ => {}
        }
    }

    fn collect_bound_names_from_pattern(pattern: &BindingPattern, names: &mut Vec<String>) {
        match pattern {
            BindingPattern::Identifier(n) => names.push(n.clone()),
            BindingPattern::ObjectPattern { properties, .. } => { for p in properties { Self::collect_bound_names_from_pattern(&p.pattern, names); } }
            BindingPattern::ArrayPattern { elements, .. } => { for e in elements { if let Some(e) = e { Self::collect_bound_names_from_pattern(&e.pattern, names); } } }
            BindingPattern::AssignmentPattern { left, .. } => Self::collect_bound_names_from_pattern(left, names),
        }
    }

    fn expr_to_binding_pattern(&self, expr: &Expression) -> Result<BindingPattern, JsValue> {
        match expr {
            Expression::Identifier(n) => Ok(BindingPattern::Identifier(n.clone())),
            Expression::ArrayLiteral { elements } => {
                let mut pats = Vec::new();
                for e in elements {
                    match e {
                        Expression::Identifier(n) => pats.push(Some(ArrayBindingElement { pattern: BindingPattern::Identifier(n.clone()), default_value: None })),
                        Expression::AssignmentExpression { left, right } => {
                            if let Expression::Identifier(n) = left.as_ref() {
                                pats.push(Some(ArrayBindingElement { pattern: BindingPattern::Identifier(n.clone()), default_value: Some(*right.clone()) }));
                            }
                        }
                        _ => pats.push(None),
                    }
                }
                Ok(BindingPattern::ArrayPattern { elements: pats, rest: None })
            }
            Expression::ObjectLiteral { properties } => {
                let mut props = Vec::new();
                for p in properties {
                    if let ObjectLiteralElement::Property { key, value } | ObjectLiteralElement::AssignmentProperty { key, value } = p {
                        let pat = self.expr_to_binding_pattern(value)?;
                        props.push(ObjectBindingElement { key: key.clone(), pattern: pat, default_value: None });
                    }
                }
                Ok(BindingPattern::ObjectPattern { properties: props, rest: None })
            }
            _ => Ok(BindingPattern::Identifier("_".into())),
        }
    }
    fn assign_pattern_internal(&mut self, pattern: &BindingPattern, val: JsValue, init: bool) -> Result<(), JsValue> {
        match pattern {
            BindingPattern::Identifier(n) => {
                let res = { let mut env = self.environment.lock().unwrap(); if init { env.initialize(n, val) } else { env.assign(n, val) } };
                res.map_err(|e| self.throw_error("ReferenceError", &e))
            }
            BindingPattern::AssignmentPattern { left, right } => {
                let effective = if val == JsValue::Undefined {
                    // evaluate default using current this (use global as fallback)
                    let gt = self.global_obj.clone();
                    self.evaluate_expression(right, &gt)?
                } else { val };
                self.assign_pattern_internal(left, effective, init)
            }
            BindingPattern::ArrayPattern { elements, rest } => {
                // get iterator from val
                let items: Vec<JsValue> = match &val {
                    JsValue::Array { data, .. } => data.lock().unwrap().clone(),
                    _ => {
                        // try to iterate via Symbol.iterator
                        let iter_sym = self.iterator_symbol.to_property_key();
                        let iter_fn = self.get_property(val.clone(), &iter_sym).unwrap_or(JsValue::Undefined);
                        if iter_fn.is_function() {
                            let iter = self.call_function(iter_fn, vec![], val.clone())?;
                            let mut items = Vec::new();
                            loop {
                                let next_fn = self.get_property(iter.clone(), "next")?;
                                let result = self.call_function(next_fn, vec![], iter.clone())?;
                                let done = self.get_property(result.clone(), "done")?.to_boolean();
                                if done { break; }
                                items.push(self.get_property(result, "value")?);
                            }
                            items
                        } else { vec![] }
                    }
                };
                for (i, elem) in elements.iter().enumerate() {
                    if let Some(elem) = elem {
                        let v = items.get(i).cloned().unwrap_or(JsValue::Undefined);
                        let mut names = Vec::new();
                        Self::collect_bound_names_from_pattern(&elem.pattern, &mut names);
                        for n in &names { self.environment.lock().unwrap().define(n.clone(), false, true); }
                        let effective = if v == JsValue::Undefined {
                            if let Some(def) = &elem.default_value {
                                let gt = self.global_obj.clone();
                                self.evaluate_expression(def, &gt)?
                            } else { v }
                        } else { v };
                        self.assign_pattern_internal(&elem.pattern, effective, init)?;
                    }
                }
                if let Some(rest_pat) = rest {
                    let rest_items = if elements.len() < items.len() { items[elements.len()..].to_vec() } else { vec![] };
                    let rest_arr = JsValue::Array { data: Arc::new(Mutex::new(rest_items)), prototype: Arc::new(Mutex::new(Some(self.array_proto.clone()))) };
                    let mut names = Vec::new();
                    Self::collect_bound_names_from_pattern(rest_pat, &mut names);
                    for n in &names { self.environment.lock().unwrap().define(n.clone(), false, true); }
                    self.assign_pattern_internal(rest_pat, rest_arr, init)?;
                }
                Ok(())
            }
            BindingPattern::ObjectPattern { properties, rest } => {
                let mut used_keys = Vec::new();
                for prop in properties {
                    let key = match &prop.key {
                        Expression::StringLiteral(s) | Expression::Identifier(s) => s.clone(),
                        Expression::NumberLiteral(n) => n.to_string(),
                        _ => {
                            let gt = self.global_obj.clone();
                            self.evaluate_expression(&prop.key, &gt)?.to_property_key()
                        }
                    };
                    used_keys.push(key.clone());
                    let v = self.get_property(val.clone(), &key).unwrap_or(JsValue::Undefined);
                    let mut names = Vec::new();
                    Self::collect_bound_names_from_pattern(&prop.pattern, &mut names);
                    for n in &names { self.environment.lock().unwrap().define(n.clone(), false, true); }
                    let effective = if v == JsValue::Undefined {
                        if let Some(def) = &prop.default_value {
                            let gt = self.global_obj.clone();
                            self.evaluate_expression(def, &gt)?
                        } else { v }
                    } else { v };
                    self.assign_pattern_internal(&prop.pattern, effective, init)?;
                }
                if let Some(rest_pat) = rest {
                    // collect remaining keys
                    let remaining: HashMap<String, PropertyDescriptor> = match &val {
                        JsValue::Object(o) => {
                            o.lock().unwrap().properties.iter()
                                .filter(|(k, _)| !used_keys.contains(k))
                                .map(|(k, v)| (k.clone(), v.clone()))
                                .collect()
                        }
                        _ => HashMap::new(),
                    };
                    let rest_obj = JsValue::Object(Arc::new(Mutex::new(ObjectData { properties: remaining, prototype: Some(self.object_proto.clone()), extensible: true })));
                    let mut names = Vec::new();
                    Self::collect_bound_names_from_pattern(rest_pat, &mut names);
                    for n in &names { self.environment.lock().unwrap().define(n.clone(), false, true); }
                    self.assign_pattern_internal(rest_pat, rest_obj, init)?;
                }
                Ok(())
            }
        }
    }
    pub fn construct(&mut self, func: JsValue, args: Vec<JsValue>, _nt: JsValue) -> Result<JsValue, JsValue> {
        let proto = self.get_property(func.clone(), "prototype").unwrap_or(self.object_proto.clone());
        let obj = JsValue::Object(Arc::new(Mutex::new(ObjectData {
            properties: HashMap::new(),
            prototype: Some(if proto == JsValue::Undefined { self.object_proto.clone() } else { proto }),
            extensible: true,
        })));
        let res = self.call_function(func, args, obj.clone())?;
        if res.is_object() { Ok(res) } else {
            match res {
                JsValue::String(s) => { self.set_property(obj.clone(), "\0primitive", JsValue::String(s))?; }
                JsValue::Number(n) => { self.set_property(obj.clone(), "\0primitive", JsValue::Number(n))?; }
                JsValue::Boolean(b) => { self.set_property(obj.clone(), "\0primitive", JsValue::Boolean(b))?; }
                _ => {}
            }
            Ok(obj)
        }
    }
}
