/*---
description: Verify function declaration and call with parameters and return value.
---*/
function add(a, b) {
    return a + b;
}

let result = add(5, 10);
assert(result === 15);

function factorial(n) {
    if (n == 1) {
        return 1;
    }
    return n * factorial(n - 1);
}

assert(factorial(5) === 120);
print("Function tests passed!");
