/*---
description: Verify closures.
---*/
function makeCounter() {
    let count = 0;
    return function() {
        count = count + 1;
        return count;
    };
}

let counter = makeCounter();
assert(counter() === 1);
assert(counter() === 2);
assert(counter() === 3);

let counter2 = makeCounter();
assert(counter2() === 1);
assert(counter() === 4);

print("Closure tests passed!");
