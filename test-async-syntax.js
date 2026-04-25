class A {
    async m(x) {
        let res = await x;
        return res + 1;
    }
}

var a = new A();
a.m(10).then(function(v) { print("async method result:", v); });

async function* asyncGen() {
    yield await 1;
    yield await 2;
}

(async function() {
    for await (const x of [10, 20]) {
        print("for await x:", x);
    }
})();
