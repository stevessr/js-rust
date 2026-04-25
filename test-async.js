async function test() {
    print("start");
    let v1 = await 10;
    print("v1:", v1);
    let v2 = await 20;
    print("v2:", v2);
    return v1 + v2;
}

test().then(function(res) { print("result:", res); });
print("main done");
