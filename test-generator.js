function* count() {
    yield 1;
    yield 2;
    return 3;
}
var g = count();
print(g.next().value); // 1
print(g.next().value); // 2
var res = g.next();
print(res.value, res.done); // 3 true
