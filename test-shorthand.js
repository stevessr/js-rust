var a = 1;
var obj = {
    a,
    m(x) { return x + this.a; }
};
print("Shorthand property a:", obj.a); // 1
print("Shorthand method m(2):", obj.m(2)); // 3
