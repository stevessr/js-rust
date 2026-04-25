var obj = {};
Object.defineProperty(obj, "getter", {
    get: function() { return this._val + "!"; }
});
Object.defineProperty(obj, "setter", {
    set: function(v) { this._val = v; }
});
obj.setter = "hello";
print("Getter/Setter test:", obj.getter); // hello!

var frozen = { a: 1 };
Object.defineProperty(frozen, "a", { writable: false });
try {
    frozen.a = 2; // Should fail (in strict) or be ignored
} catch (e) {}
print("ReadOnly test:", frozen.a); // 1
