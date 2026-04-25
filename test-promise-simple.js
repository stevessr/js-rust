var p = new Promise(function(res) {
    res(42);
});
p.then(function(v) {
    print("Resolved:", v);
});
