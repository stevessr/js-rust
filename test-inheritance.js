class A {
    constructor(x) { this.x = x; }
    m() { return "A" + this.x; }
}
class B extends A {
    constructor(x, y) {
        super(x);
        this.y = y;
    }
    m() { return "B" + this.y + super.m(); }
}
let b = new B(1, 2);
print(b.m()); // Should print B2A1
