// Math
print("Math.abs(-5):", Math.abs(-5));
print("Math.floor(4.7):", Math.floor(4.7));
print("Math.sqrt(16):", Math.sqrt(16));
print("Math.pow(2, 3):", Math.pow(2, 3));
print("Math.PI:", Math.PI > 3.14);

// JSON
var obj = { a: 1, b: "hello", c: [1, 2] };
var s = JSON.stringify(obj);
print("JSON.stringify:", s);
var obj2 = JSON.parse(s);
print("JSON.parse.a:", obj2.a);
print("JSON.parse.c[1]:", obj2.c[1]);

// Map
var m = new Map();
m.set("key", "value");
m.set(1, 42);
print("Map.get(key):", m.get("key"));
print("Map.get(1):", m.get(1));
print("Map.has(key):", m.has("key"));
print("Map.has(other):", m.has("other"));

// Set
var set = new Set();
set.add(1);
set.add(1); // duplicate
set.add("hello");
print("Set.has(1):", set.has(1));
print("Set.has(hello):", set.has("hello"));
print("Set.has(2):", set.has(2));

// Proxy
var target = { a: 1 };
var handler = {
    get: function(t, prop, receiver) {
        if (prop === "b") return 42;
        return t[prop];
    },
    set: function(t, prop, val, receiver) {
        if (prop === "c") {
            t[prop] = val * 2;
            return true;
        }
        t[prop] = val;
        return true;
    }
};
var p = new Proxy(target, handler);
print("Proxy.get(a):", p.a);
print("Proxy.get(b):", p.b);
p.a = 10;
print("Proxy.set(a):", p.a);
p.c = 21;
print("Proxy.set(c):", p.c);
print("Target.c:", target.c);

// Map size
var m2 = new Map();
m2.set(1, 1);
m2.set(2, 2);
print("Map.size:", m2.size);

// Set size
var s2 = new Set();
s2.add(1);
s2.add(2);
s2.add(1);
print("Set.size:", s2.size);
