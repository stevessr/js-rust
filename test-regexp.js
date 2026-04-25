var r = /ab+c/i;
print("RegExp literal:", r); // /ab+c/i
print("r.test('aBbc'):", r.test('aBbc')); // true
print("r.test('xyz'):", r.test('xyz')); // false

var r2 = new RegExp("foo", "g");
print("new RegExp:", r2); // /foo/g
print("r2.test('foo'):", r2.test('foo')); // true

var ex = /b(c+)d/.exec("abcddee");
print("exec result length:", ex ? ex.length : "null");
if (ex) {
    print("exec[0]:", ex[0]);
    print("exec[1]:", ex[1]);
}
