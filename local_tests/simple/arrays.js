/*---
description: Verify array creation, access, and mutation.
---*/
let arr = [1, 2, 3];
assert(arr.length === 3);
assert(arr[0] === 1);
assert(arr[1] === 2);
assert(arr[2] === 3);

arr[1] = 20;
assert(arr[1] === 20);

arr[3] = 40;
assert(arr.length === 4);
assert(arr[3] === 40);

print("Array tests passed!");
