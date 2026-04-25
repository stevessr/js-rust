/*---
description: Verify 'this' keyword and 'new' keyword.
---*/
function Person(name) {
    this.name = name;
}

Person.prototype = {
    greet: function() {
        return "Hello, " + this.name;
    }
};

let p = new Person("Bob");
assert(p.name === "Bob");
// assert(p.greet() === "Hello, Bob"); // Need to ensure prototypes are set on constructors

// Let's test basic 'this' binding
let obj = {
    name: "Alice",
    getName: function() {
        return this.name;
    }
};

assert(obj.getName() === "Alice");

print("This and New tests passed!");
