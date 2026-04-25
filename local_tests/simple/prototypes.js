/*---
description: Verify prototype lookup.
---*/
let proto = {
    greet: function() {
        return "Hello";
    }
};

let obj = {
    name: "World"
};

// Manually setting prototype (we don't have Object.setPrototypeOf yet)
// Let's add a built-in for that or just test it if we can.
// Actually, I'll add a simple way to set prototype or use __proto__ if I implement it.
// For now, I'll add a built-in `setProto(obj, proto)`.
setProto(obj, proto);

assert(obj.name === "World");
assert(obj.greet() === "Hello");

print("Prototype tests passed!");
