/*---
description: Verify try-catch-finally.
---*/
let result = "";
try {
    throw "Error occurred";
} catch (e) {
    result = e;
} finally {
    result = result + " - finally";
}

assert(result === "Error occurred - finally");

function fail() {
    throw "Fail";
}

try {
    fail();
} catch (err) {
    assert(err === "Fail");
}

print("Try-catch tests passed!");
