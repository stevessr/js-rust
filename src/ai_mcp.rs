use crate::interpreter::Interpreter;
use crate::value::{JsValue, PropertyDescriptor, ObjectData};
use std::sync::{Arc, Mutex};
use std::collections::HashMap;

pub fn init_ai_mcp(interp: &mut Interpreter) {
    let ai_obj = create_object(interp);

    // --- OpenAI (OpenAI SDK style) ---
    let openai_ctor = JsValue::new_native(Arc::new(move |interp, this, args| {
        let config = args.get(0).cloned().unwrap_or(JsValue::Undefined);
        let api_key = interp.get_property(config.clone(), "apiKey").unwrap_or(JsValue::Undefined).to_string_js();
        let base_url = interp.get_property(config.clone(), "baseURL").unwrap_or(JsValue::String("https://api.openai.com/v1".into())).to_string_js();

        let chat_obj = create_object(interp);
        let completions_obj = create_object(interp);
        let api_key_clone = api_key.clone();
        let base_url_clone = base_url.clone();
        
        let create_fn = JsValue::new_native(Arc::new(move |interp, _this, args| {
            let options = args.get(0).cloned().unwrap_or(JsValue::Undefined);
            call_ai_api(interp, "openai", &api_key_clone, &base_url_clone, None, options)
        }));

        interp.set_property(completions_obj.clone(), "create", create_fn).unwrap();
        interp.set_property(chat_obj.clone(), "completions", completions_obj).unwrap();
        interp.set_property(this.clone(), "chat", chat_obj).unwrap();
        Ok(this)
    }));
    interp.set_property(ai_obj.clone(), "OpenAI", openai_ctor).unwrap();

    // --- Gemini (Google AI SDK style) ---
    let gemini_ctor = JsValue::new_native(Arc::new(move |interp, this, args| {
        // Constructor: new GoogleGenerativeAI(apiKey)
        let api_key = args.get(0).cloned().unwrap_or(JsValue::Undefined).to_string_js();
        let api_key_clone = api_key.clone();

        let get_model_fn = JsValue::new_native(Arc::new(move |interp, _this, args| {
            let config = args.get(0).cloned().unwrap_or(JsValue::Undefined);
            let model_name = interp.get_property(config, "model").unwrap_or(JsValue::String("gemini-1.5-flash".into())).to_string_js();
            
            let model_obj = create_object(interp);
            let api_key_inner = api_key_clone.clone();
            let model_name_inner = model_name.clone();

            let generate_fn = JsValue::new_native(Arc::new(move |interp, _this, args| {
                let input = args.get(0).cloned().unwrap_or(JsValue::Undefined);
                // Wrap simple string input to common format if needed
                let options = if matches!(input, JsValue::String(_)) {
                    let mut props = HashMap::new();
                    props.insert("contents".to_string(), PropertyDescriptor::default_data(
                        JsValue::Array { 
                            data: Arc::new(Mutex::new(vec![
                                json_to_val(interp, &serde_json::json!({"role": "user", "parts": [{"text": input.to_string_js()}]}))
                            ])),
                            prototype: Arc::new(Mutex::new(Some(interp.array_proto.clone())))
                        }
                    ));
                    JsValue::Object(Arc::new(Mutex::new(ObjectData { properties: props, prototype: Some(interp.object_proto.clone()), extensible: true })))
                } else {
                    input
                };

                call_ai_api(interp, "gemini", &api_key_inner, "", Some(&model_name_inner), options)
            }));

            interp.set_property(model_obj.clone(), "generateContent", generate_fn).unwrap();
            Ok(model_obj)
        }));

        interp.set_property(this.clone(), "getGenerativeModel", get_model_fn).unwrap();
        Ok(this)
    }));
    interp.set_property(ai_obj.clone(), "GoogleGenerativeAI", gemini_ctor).unwrap();

    // --- Anthropic (Anthropic SDK style) ---
    let anthropic_ctor = JsValue::new_native(Arc::new(move |interp, this, args| {
        let config = args.get(0).cloned().unwrap_or(JsValue::Undefined);
        let api_key = interp.get_property(config.clone(), "apiKey").unwrap_or(JsValue::Undefined).to_string_js();

        let messages_obj = create_object(interp);
        let api_key_clone = api_key.clone();
        
        let create_fn = JsValue::new_native(Arc::new(move |interp, _this, args| {
            let options = args.get(0).cloned().unwrap_or(JsValue::Undefined);
            call_ai_api(interp, "anthropic", &api_key_clone, "", None, options)
        }));

        interp.set_property(messages_obj.clone(), "create", create_fn).unwrap();
        interp.set_property(this.clone(), "messages", messages_obj).unwrap();
        Ok(this)
    }));
    interp.set_property(ai_obj.clone(), "Anthropic", anthropic_ctor).unwrap();

    interp.environment.lock().unwrap().set("ai".to_string(), ai_obj.clone());
    crate::ai_vercel::init_vercel_ai(interp, &ai_obj);

    // --- MCP ---
    let mcp_obj = create_object(interp);
    let mcp_call_tool = JsValue::new_native(Arc::new(move |interp, _this, args| {
        let server = args.get(0).cloned().unwrap_or(JsValue::Undefined).to_string_js();
        let tool = args.get(1).cloned().unwrap_or(JsValue::Undefined).to_string_js();
        let arguments = args.get(2).cloned().unwrap_or(JsValue::Undefined);
        call_mcp_tool(interp, server, tool, arguments)
    }));
    interp.set_property(mcp_obj.clone(), "callTool", mcp_call_tool).unwrap();
    interp.environment.lock().unwrap().set("mcp".to_string(), mcp_obj);
}

fn create_object(interp: &Interpreter) -> JsValue {
    JsValue::Object(Arc::new(Mutex::new(ObjectData {
        properties: HashMap::new(),
        prototype: Some(interp.object_proto.clone()),
        extensible: true,
    })))
}

fn call_ai_api(interp: &mut Interpreter, provider: &str, api_key: &str, base_url: &str, model: Option<&str>, options: JsValue) -> Result<JsValue, JsValue> {
    let promise_ctor = interp.environment.lock().unwrap().get("Promise").unwrap_or(JsValue::Undefined);
    if matches!(promise_ctor, JsValue::Undefined) {
        return Err(JsValue::String("Promise constructor not found".into()));
    }

    let provider = provider.to_string();
    let api_key = api_key.to_string();
    let base_url = base_url.to_string();
    let model = model.map(|s| s.to_string());
    let options_json = val_to_json(interp, options);

    {
        let mut count = interp.active_async_count.lock().unwrap();
        *count += 1;
    }

    let microtask_queue = interp.microtask_queue.clone();
    let active_async_count = interp.active_async_count.clone();

    let runner = JsValue::new_native(Arc::new(move |_interp, _this, args| {
        let resolve = args.get(0).cloned().unwrap_or(JsValue::Undefined);
        let reject = args.get(1).cloned().unwrap_or(JsValue::Undefined);

        let provider = provider.clone();
        let api_key = api_key.clone();
        let base_url = base_url.clone();
        let model = model.clone();
        let options_json = options_json.clone();
        let microtask_queue = microtask_queue.clone();
        let active_async_count = active_async_count.clone();

        std::thread::spawn(move || {
            let result = perform_ai_request(&provider, &api_key, &base_url, model, options_json);
            
            let task = JsValue::new_native(Arc::new(move |interp, _this, _args| {
                match &result {
                    Ok(val) => {
                        let js_val = json_to_val(interp, val);
                        interp.call_function(resolve.clone(), vec![js_val], JsValue::Undefined).unwrap();
                    }
                    Err(err) => {
                        interp.call_function(reject.clone(), vec![JsValue::String(err.clone())], JsValue::Undefined).unwrap();
                    }
                }
                {
                    let mut count = active_async_count.lock().unwrap();
                    *count -= 1;
                }
                Ok(JsValue::Undefined)
            }));

            microtask_queue.lock().unwrap().push(task);
        });

        Ok(JsValue::Undefined)
    }));

    let proto = interp.get_property(promise_ctor.clone(), "prototype").ok();
    let promise_obj = JsValue::Object(Arc::new(Mutex::new(ObjectData { properties: HashMap::new(), prototype: proto, extensible: true })));
    interp.call_function(promise_ctor, vec![runner], promise_obj.clone())?;
    Ok(promise_obj)
}

fn perform_ai_request(provider: &str, api_key: &str, base_url: &str, model: Option<String>, options: serde_json::Value) -> Result<serde_json::Value, String> {
    let client = reqwest::blocking::Client::new();
    
    match provider {
        "openai" => {
            let url = if base_url.is_empty() { 
                "https://api.openai.com/v1/chat/completions".to_string() 
            } else { 
                if base_url.ends_with("/chat/completions") { 
                    base_url.to_string() 
                } else { 
                    format!("{}/chat/completions", base_url.trim_end_matches('/')) 
                }
            };
            let response = client.post(url)
                .header("Authorization", format!("Bearer {}", api_key))
                .json(&options)
                .send()
                .map_err(|e| e.to_string())?;
            response.json().map_err(|e| e.to_string())
        }
        "gemini" => {
            let model_name = model.or_else(|| options["model"].as_str().map(|s| s.to_string())).unwrap_or_else(|| "gemini-1.5-flash".to_string());
            let url = format!("https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent?key={}", model_name, api_key);
            
            // If already in Gemini format, use as is, otherwise convert
            let gemini_payload = if options["contents"].is_array() {
                options
            } else if options["messages"].is_array() {
                let contents: Vec<serde_json::Value> = options["messages"].as_array().unwrap().iter().map(|m| {
                    serde_json::json!({
                        "role": if m["role"] == "user" { "user" } else { "model" },
                        "parts": [{ "text": m["content"] }]
                    })
                }).collect();
                serde_json::json!({ "contents": contents })
            } else {
                options
            };

            let response = client.post(url)
                .json(&gemini_payload)
                .send()
                .map_err(|e| e.to_string())?;
            response.json().map_err(|e| e.to_string())
        }
        "anthropic" => {
            let response = client.post("https://api.anthropic.com/v1/messages")
                .header("x-api-key", api_key)
                .header("anthropic-version", "2023-06-01")
                .json(&options)
                .send()
                .map_err(|e| e.to_string())?;
            response.json().map_err(|e| e.to_string())
        }
        _ => Err(format!("Unknown provider: {}", provider))
    }
}

// Helpers
fn call_mcp_tool(interp: &mut Interpreter, server: String, tool: String, arguments: JsValue) -> Result<JsValue, JsValue> {
    let promise_ctor = interp.environment.lock().unwrap().get("Promise").unwrap_or(JsValue::Undefined);
    let arguments_json = val_to_json(interp, arguments);
    { let mut count = interp.active_async_count.lock().unwrap(); *count += 1; }
    let microtask_queue = interp.microtask_queue.clone();
    let active_async_count = interp.active_async_count.clone();
    let runner = JsValue::new_native(Arc::new(move |_interp, _this, args| {
        let resolve = args.get(0).cloned().unwrap_or(JsValue::Undefined);
        let reject = args.get(1).cloned().unwrap_or(JsValue::Undefined);
        let server = server.clone();
        let tool = tool.clone();
        let arguments_json = arguments_json.clone();
        let microtask_queue = microtask_queue.clone();
        let active_async_count = active_async_count.clone();
        std::thread::spawn(move || {
            let result: Result<serde_json::Value, String> = Ok(serde_json::json!({ "status": "success", "message": format!("Called tool {} on server {}", tool, server), "data": arguments_json }));
            let task = JsValue::new_native(Arc::new(move |interp, _this, _args| {
                match &result {
                    Ok(val) => {
                        let js_val = json_to_val(interp, val);
                        interp.call_function(resolve.clone(), vec![js_val], JsValue::Undefined).unwrap();
                    }
                    Err(err) => {
                        interp.call_function(reject.clone(), vec![JsValue::String(err.to_string())], JsValue::Undefined).unwrap();
                    }
                }
                { let mut count = active_async_count.lock().unwrap(); *count -= 1; }
                Ok(JsValue::Undefined)
            }));
            microtask_queue.lock().unwrap().push(task);
        });
        Ok(JsValue::Undefined)
    }));
    let proto = interp.get_property(promise_ctor.clone(), "prototype").ok();
    let promise_obj = JsValue::Object(Arc::new(Mutex::new(ObjectData { properties: HashMap::new(), prototype: proto, extensible: true })));
    interp.call_function(promise_ctor, vec![runner], promise_obj.clone())?;
    Ok(promise_obj)
}

pub fn val_to_json(interp: &mut Interpreter, val: JsValue) -> serde_json::Value {
    match val {
        JsValue::Number(n) => serde_json::Value::Number(serde_json::Number::from_f64(n).unwrap()),
        JsValue::String(s) => serde_json::Value::String(s),
        JsValue::Boolean(b) => serde_json::Value::Bool(b),
        JsValue::Null => serde_json::Value::Null,
        JsValue::Array { data, .. } => {
            let arr = data.lock().unwrap();
            let vec: Vec<serde_json::Value> = arr.iter().map(|v| val_to_json(interp, v.clone())).collect();
            serde_json::Value::Array(vec)
        }
        JsValue::Object(o) => {
            let mut map = serde_json::Map::new();
            let data = o.lock().unwrap();
            for (k, v) in &data.properties {
                if let Some(val) = &v.value {
                    map.insert(k.clone(), val_to_json(interp, val.clone()));
                }
            }
            serde_json::Value::Object(map)
        }
        _ => serde_json::Value::Null,
    }
}

pub fn json_to_val(interp: &mut Interpreter, json: &serde_json::Value) -> JsValue {
    match json {
        serde_json::Value::Number(n) => JsValue::Number(n.as_f64().unwrap_or(0.0)),
        serde_json::Value::String(s) => JsValue::String(s.clone()),
        serde_json::Value::Bool(b) => JsValue::Boolean(*b),
        serde_json::Value::Null => JsValue::Null,
        serde_json::Value::Array(a) => {
            let vec: Vec<JsValue> = a.iter().map(|v| json_to_val(interp, v)).collect();
            JsValue::Array {
                data: Arc::new(Mutex::new(vec)),
                prototype: Arc::new(Mutex::new(Some(interp.array_proto.clone()))),
            }
        }
        serde_json::Value::Object(o) => {
            let mut props = HashMap::new();
            for (k, v) in o {
                props.insert(k.clone(), PropertyDescriptor::default_data(json_to_val(interp, v)));
            }
            JsValue::Object(Arc::new(Mutex::new(ObjectData {
                properties: props,
                prototype: Some(interp.object_proto.clone()),
                extensible: true,
            })))
        }
    }
}
