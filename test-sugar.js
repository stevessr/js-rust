// Object Spread
var obj1 = { a: 1, b: 2 };
var obj2 = { ...obj1, c: 3 };
print("Object Spread:", JSON.stringify(obj2)); // {"a":1,"b":2,"c":3}

// Array Spread
var arr1 = [1, 2];
var arr2 = [0, ...arr1, 3];
print("Array Spread:", JSON.stringify(arr2)); // [0,1,2,3]

// Function Spread
function sum(a, b, c) { return a + b + c; }
print("Function Spread:", sum(...[1, 2, 3])); // 6

// Array Destructuring with Rest
var [head, ...tail] = [1, 2, 3, 4];
print("Array Destructuring - head:", head); //  head: 1
print("Array Destructuring - tail:", JSON.stringify(tail)); // tail: [2,3,4]

// Object Destructuring with Rest
var { x, ...rest } = { x: 10, y: 20, z: 30 };
print("Object Destructuring - x:", x); // x: 10
print("Object Destructuring - rest:", JSON.stringify(rest)); // rest: {"y":20,"z":30}

// Default values in destructuring
var [d = 100] = [];
print("Default value - d:", d); // 100
var { e = 200 } = {};
print("Default value - e:", e); // 200

// Rest parameters
function f(first, ...others) {
    print("f - first:", first);
    print("f - others:", JSON.stringify(others));
}
f(1, 2, 3); // f - first: 1, f - others: [2,3]
