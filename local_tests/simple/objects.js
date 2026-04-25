/*---
description: Verify object creation, property access, and mutation.
---*/
let person = {
    name: "Alice",
    age: 30
};

assert(person.name === "Alice");
assert(person.age === 30);

person.age = 31;
assert(person.age === 31);

person["job"] = "Engineer";
assert(person.job === "Engineer");
assert(person["job"] === "Engineer");

let key = "name";
assert(person[key] === "Alice");

print("Object tests passed!");
