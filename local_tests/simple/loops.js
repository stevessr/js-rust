/*---
description: Verify loops (while, for, break, continue).
---*/
let sum = 0;
let i = 1;
while (i <= 10) {
    sum = sum + i;
    i = i + 1;
}
assert(sum === 55);

let sum2 = 0;
for (let j = 1; j <= 10; j = j + 1) {
    sum2 = sum2 + j;
}
assert(sum2 === 55);

let sum3 = 0;
for (let k = 1; k <= 100; k = k + 1) {
    if (k == 5) {
        continue;
    }
    if (k == 10) {
        break;
    }
    sum3 = sum3 + k;
}
// 1+2+3+4 + 6+7+8+9 = 40
assert(sum3 === 40);

print("Loop tests passed!");
