use crate::interpreter::Interpreter;
use crate::value::{JsValue, PropertyDescriptor, ObjectData};
use std::sync::{Arc, Mutex};
use std::collections::HashMap;

pub fn init_vercel_ai(interp: &mut Interpreter, ai_obj: &JsValue) {
    let openai_provider = create_provider(interp, "openai");
    interp.set_property(ai_obj.clone(), "openai", openai_provider).unwrap();

    let anthropic_provider = create_provider(interp, "anthropic");
    interp.set_property(ai_obj.clone(), "anthropic", anthropic_provider).unwrap();

    let google_provider = create_provider(interp, "google");
    interp.set_property(ai_obj.clone(), "google", google_provider).unwrap();

    let generate_text_fn = JsValue::new_native(Arc::new(move |interp, _this, args| {
        call_vercel_sdk(interp, args.get(0).cloned().unwrap_or(JsValue::Undefined), "text", false)
    }));
    interp.set_property(ai_obj.clone(), "generateText", generate_text_fn).unwrap();

    let stream_text_fn = JsValue::new_native(Arc::new(move |interp, _this, args| {
        call_vercel_sdk(interp, args.get(0).cloned().unwrap_or(JsValue::Undefined), "text", true)
    }));
    interp.set_property(ai_obj.clone(), "streamText", stream_text_fn).unwrap();

    let generate_object_fn = JsValue::new_native(Arc::new(move |interp, _this, args| {
        call_vercel_sdk(interp, args.get(0).cloned().unwrap_or(JsValue::Undefined), "object", false)
    }));
    interp.set_property(ai_obj.clone(), "generateObject", generate_object_fn).unwrap();

    let stream_object_fn = JsValue::new_native(Arc::new(move |interp, _this, args| {
        call_vercel_sdk(interp, args.get(0).cloned().unwrap_or(JsValue::Undefined), "object", true)
    }));
    interp.set_property(ai_obj.clone(), "streamObject", stream_object_fn).unwrap();
}

fn create_provider(interp: &mut Interpreter, provider_name: &str) -> JsValue {
    let name = provider_name.to_string();
    JsValue::new_native(Arc::new(move |interp, _this, args| {
        let model_id = args.get(0).cloned().unwrap_or(JsValue::String("".into())).to_string_js();
        let mut props = HashMap::new();
        props.insert("provider".to_string(), PropertyDescriptor::default_data(JsValue::String(name.clone())));
        props.insert("modelId".to_string(), PropertyDescriptor::default_data(JsValue::String(model_id)));
        Ok(JsValue::Object(Arc::new(Mutex::new(ObjectData {
            properties: props,
            prototype: Some(interp.object_proto.clone()),
            extensible: true,
        }))))
    }))
}

fn call_vercel_sdk(interp: &mut Interpreter, options: JsValue, mode: &str, is_stream: bool) -> Result<JsValue, JsValue> {
    let promise_ctor = interp.environment.lock().unwrap().get("Promise").unwrap_or(JsValue::Undefined);
    
    let model_obj = interp.get_property(options.clone(), "model").unwrap_or(JsValue::Undefined);
    let provider = interp.get_property(model_obj.clone(), "provider").unwrap_or(JsValue::Undefined).to_string_js();
    let model_id = interp.get_property(model_obj.clone(), "modelId").unwrap_or(JsValue::Undefined).to_string_js();

    let options_json = crate::ai_mcp::val_to_json(interp, options);

    let api_key = match provider.as_str() {
        "openai" => std::env::var("OPENAI_API_KEY").unwrap_or_default(),
        "google" => std::env::var("GEMINI_API_KEY").unwrap_or_default(),
        "anthropic" => std::env::var("ANTHROPIC_API_KEY").unwrap_or_default(),
        _ => "".to_string(),
    };

    let microtask_queue = interp.microtask_queue.clone();
    let active_async_count = interp.active_async_count.clone();

    // Mapping Vercel SDK request to OpenAI format for simplicity
    let mut payload = vercel_to_openai(&model_id, &options_json, is_stream, mode);

    let provider_clone = provider.clone();
    let is_stream_clone = is_stream;
    let mode_clone = mode.to_string();

    {
        let mut count = interp.active_async_count.lock().unwrap();
        *count += 1;
    }

    let runner = JsValue::new_native(Arc::new(move |interp, _this, args| {
        let resolve = args.get(0).cloned().unwrap_or(JsValue::Undefined);
        let reject = args.get(1).cloned().unwrap_or(JsValue::Undefined);

        let provider = provider_clone.clone();
        let api_key = api_key.clone();
        let payload = payload.clone();
        let is_stream = is_stream_clone;
        let mode = mode_clone.clone();
        let microtask_queue = microtask_queue.clone();
        let active_async_count = active_async_count.clone();

        std::thread::spawn(move || {
            let result = perform_request(&provider, &api_key, payload, is_stream);
            
            let task = JsValue::new_native(Arc::new(move |interp, _this, _args| {
                match &result {
                    Ok(val) => {
                        let mut response_props = HashMap::new();
                        
                        if is_stream {
                            let stream_val = create_async_iterator(interp, val.clone());
                            if mode == "text" {
                                response_props.insert("textStream".to_string(), PropertyDescriptor::default_data(stream_val));
                            } else {
                                response_props.insert("objectStream".to_string(), PropertyDescriptor::default_data(stream_val));
                            }
                        } else {
                            if mode == "text" {
                                let text = val["choices"][0]["message"]["content"].as_str().unwrap_or("");
                                response_props.insert("text".to_string(), PropertyDescriptor::default_data(JsValue::String(text.to_string())));
                                
                                // Tool calls map
                                if let Some(tool_calls) = val["choices"][0]["message"]["tool_calls"].as_array() {
                                    let mut tools = Vec::new();
                                    for tc in tool_calls {
                                        if let Some(function) = tc.get("function") {
                                            let mut tc_props = HashMap::new();
                                            tc_props.insert("toolName".to_string(), PropertyDescriptor::default_data(JsValue::String(function["name"].as_str().unwrap_or("").to_string())));
                                            tc_props.insert("args".to_string(), PropertyDescriptor::default_data(JsValue::String(function["arguments"].as_str().unwrap_or("{}").to_string())));
                                            tools.push(JsValue::Object(Arc::new(Mutex::new(ObjectData {
                                                properties: tc_props,
                                                prototype: Some(interp.object_proto.clone()),
                                                extensible: true
                                            }))));
                                        }
                                    }
                                    response_props.insert("toolCalls".to_string(), PropertyDescriptor::default_data(JsValue::Array {
                                        data: Arc::new(Mutex::new(tools)),
                                        prototype: Arc::new(Mutex::new(Some(interp.array_proto.clone())))
                                    }));
                                }
                            } else {
                                // Object generation
                                let text = val["choices"][0]["message"]["content"].as_str().unwrap_or("{}");
                                let js_obj = crate::ai_mcp::json_to_val(interp, &serde_json::from_str(text).unwrap_or(serde_json::json!({})));
                                response_props.insert("object".to_string(), PropertyDescriptor::default_data(js_obj));
                            }
                        }

                        let res_obj = JsValue::Object(Arc::new(Mutex::new(ObjectData {
                            properties: response_props,
                            prototype: Some(interp.object_proto.clone()),
                            extensible: true
                        })));
                        
                        interp.call_function(resolve.clone(), vec![res_obj], JsValue::Undefined).unwrap();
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

fn vercel_to_openai(model_id: &str, options: &serde_json::Value, stream: bool, mode: &str) -> serde_json::Value {
    let mut payload = serde_json::json!({
        "model": model_id,
        "stream": stream,
    });
    
    let mut messages = Vec::new();
    if let Some(system) = options.get("system").and_then(|s| s.as_str()) {
        messages.push(serde_json::json!({"role": "system", "content": system}));
    }
    if let Some(msgs) = options.get("messages").and_then(|m| m.as_array()) {
        for m in msgs {
            messages.push(m.clone());
        }
    }
    if let Some(prompt) = options.get("prompt").and_then(|p| p.as_str()) {
        messages.push(serde_json::json!({"role": "user", "content": prompt}));
    }
    
    payload["messages"] = serde_json::Value::Array(messages);

    if mode == "object" {
        payload["response_format"] = serde_json::json!({ "type": "json_object" });
    }

    if let Some(tools_obj) = options.get("tools").and_then(|t| t.as_object()) {
        let mut tools = Vec::new();
        for (name, tool) in tools_obj {
            tools.push(serde_json::json!({
                "type": "function",
                "function": {
                    "name": name,
                    "description": tool.get("description").unwrap_or(&serde_json::Value::Null),
                    "parameters": tool.get("parameters").unwrap_or(&serde_json::json!({"type": "object", "properties": {}})),
                }
            }));
        }
        payload["tools"] = serde_json::Value::Array(tools);
    }
    
    payload
}

fn perform_request(provider: &str, api_key: &str, payload: serde_json::Value, stream: bool) -> Result<serde_json::Value, String> {
    let client = reqwest::blocking::Client::new();
    let url = if provider == "openai" {
        "https://api.openai.com/v1/chat/completions"
    } else if provider == "google" {
        "https://api.openai.com/v1/chat/completions" // Use OpenAI compatibility endpoint for simplicity
    } else {
        "https://api.openai.com/v1/chat/completions"
    };

    let mut request = client.post(url).header("Authorization", format!("Bearer {}", api_key));
    if provider == "anthropic" {
        request = request.header("x-api-key", api_key).header("anthropic-version", "2023-06-01");
    }

    if stream {
        // Mock streaming response array for simplicity since real streaming needs BufReader
        // In a real impl, we'd use response.bytes() or similar.
        let response = request.json(&payload).send().map_err(|e| e.to_string())?;
        use std::io::{BufReader, BufRead};
        let reader = BufReader::new(response);
        let mut chunks = Vec::new();
        for line in reader.lines() {
            if let Ok(l) = line {
                if l.starts_with("data: ") && l != "data: [DONE]" {
                    if let Ok(json) = serde_json::from_str::<serde_json::Value>(&l[6..]) {
                        if let Some(text) = json["choices"][0]["delta"]["content"].as_str() {
                            chunks.push(serde_json::Value::String(text.to_string()));
                        }
                    }
                }
            }
        }
        Ok(serde_json::Value::Array(chunks))
    } else {
        let response = request.json(&payload).send().map_err(|e| e.to_string())?;
        response.json().map_err(|e| e.to_string())
    }
}

fn create_async_iterator(interp: &mut Interpreter, data: serde_json::Value) -> JsValue {
    let chunks = data.as_array().cloned().unwrap_or_default();
    let index = Arc::new(Mutex::new(0));

    let next_fn = JsValue::new_native(Arc::new(move |interp, _this, _args| {
        let promise_ctor = interp.environment.lock().unwrap().get("Promise").unwrap_or(JsValue::Undefined);
        let chunks_inner = chunks.clone();
        let index_inner = index.clone();
        
        let runner = JsValue::new_native(Arc::new(move |interp, _this, args| {
            let resolve = args.get(0).cloned().unwrap_or(JsValue::Undefined);
            let mut i = index_inner.lock().unwrap();
            let mut res_props = HashMap::new();
            
            if *i < chunks_inner.len() {
                res_props.insert("value".to_string(), PropertyDescriptor::default_data(JsValue::String(chunks_inner[*i].as_str().unwrap_or("").to_string())));
                res_props.insert("done".to_string(), PropertyDescriptor::default_data(JsValue::Boolean(false)));
                *i += 1;
            } else {
                res_props.insert("value".to_string(), PropertyDescriptor::default_data(JsValue::Undefined));
                res_props.insert("done".to_string(), PropertyDescriptor::default_data(JsValue::Boolean(true)));
            }
            
            let res_obj = JsValue::Object(Arc::new(Mutex::new(ObjectData { properties: res_props, prototype: Some(interp.object_proto.clone()), extensible: true })));
            interp.call_function(resolve, vec![res_obj], JsValue::Undefined).unwrap();
            Ok(JsValue::Undefined)
        }));

        let proto = interp.get_property(promise_ctor.clone(), "prototype").ok();
        let promise_obj = JsValue::Object(Arc::new(Mutex::new(ObjectData { properties: HashMap::new(), prototype: proto, extensible: true })));
        interp.call_function(promise_ctor, vec![runner], promise_obj.clone()).unwrap();
        Ok(promise_obj)
    }));

    let mut iter_props = HashMap::new();
    iter_props.insert("next".to_string(), PropertyDescriptor::default_data(next_fn));
    
    let iter_obj = JsValue::Object(Arc::new(Mutex::new(ObjectData {
        properties: iter_props,
        prototype: Some(interp.object_proto.clone()),
        extensible: true
    })));

    let async_iter_symbol = interp.async_iterator_symbol.clone();
    let iter_symbol_fn = JsValue::new_native(Arc::new(move |_, this, _| Ok(this.clone())));
    let async_iter_key = match async_iter_symbol {
        JsValue::Symbol { description, .. } => description.unwrap_or_else(|| "Symbol.asyncIterator".to_string()),
        other => other.to_string_js(),
    };
    interp.set_property(iter_obj.clone(), &async_iter_key, iter_symbol_fn).unwrap();
    
    iter_obj
}
