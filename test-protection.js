// preventExtensions
var obj = { a: 1 };
print("Initially extensible:", Object.isExtensible(obj)); // true
Object.preventExtensions(obj);
print("After preventExtensions:", Object.isExtensible(obj)); // false
try {
    obj.b = 2; // Should fail
} catch (e) {
    print("Caught expected error adding property to non-extensible object");
}
print("obj.b:", obj.b); // undefined

// seal
var sealed = { x: 10 };
Object.seal(sealed);
print("Is sealed:", Object.isSealed(sealed)); // true
sealed.x = 20; // Writable is still true
print("sealed.x after modification:", sealed.x); // 20
try {
    Object.defineProperty(sealed, "x", { configurable: true }); // Should fail
} catch (e) {
    print("Caught expected error reconfiguring sealed property");
}

// freeze
var frozen = { y: 100 };
Object.freeze(frozen);
print("Is frozen:", Object.isFrozen(frozen)); // true
try {
    frozen.y = 200; // Should fail
} catch (e) {
    print("Caught expected error modifying frozen property");
}
print("frozen.y:", frozen.y); // 100
