use std::sync::{Arc, Mutex};
use crate::value::JsValue;
use crate::value::ObjectData;

pub enum HeapObject {
    Object(ObjectData),
    Array(Vec<JsValue>),
    // ...
}

pub struct Heap {
    objects: Vec<Option<HeapObject>>,
    free_list: Vec<usize>,
}

impl Heap {
    pub fn new() -> Self {
        Heap {
            objects: Vec::new(),
            free_list: Vec::new(),
        }
    }

    pub fn alloc(&mut self, obj: HeapObject) -> usize {
        if let Some(idx) = self.free_list.pop() {
            self.objects[idx] = Some(obj);
            idx
        } else {
            self.objects.push(Some(obj));
            self.objects.len() - 1
        }
    }

    pub fn get(&self, idx: usize) -> Option<&HeapObject> {
        self.objects.get(idx)?.as_ref()
    }

    pub fn get_mut(&mut self, idx: usize) -> Option<&mut HeapObject> {
        self.objects.get_mut(idx)?.as_mut()
    }

    pub fn gc(&mut self, roots: &[usize]) {
        let mut marked = vec![false; self.objects.len()];
        let mut worklist = roots.to_vec();

        while let Some(idx) = worklist.pop() {
            if marked[idx] { continue; }
            marked[idx] = true;
            
            // Trace children
            if let Some(Some(obj)) = self.objects.get(idx) {
                match obj {
                    HeapObject::Object(data) => {
                        for val in data.properties.values() {
                            if let JsValue::Object(child_idx) = val {
                                worklist.push(*child_idx);
                            }
                        }
                        if let Some(JsValue::Object(proto_idx)) = &data.prototype {
                            worklist.push(*proto_idx);
                        }
                    }
                    HeapObject::Array(arr) => {
                        for val in arr {
                            if let JsValue::Object(child_idx) = val {
                                worklist.push(*child_idx);
                            }
                        }
                    }
                }
            }
        }

        // Sweep
        for i in 0..self.objects.len() {
            if !marked[i] && self.objects[i].is_some() {
                self.objects[i] = None;
                self.free_list.push(i);
            }
        }
    }
}
