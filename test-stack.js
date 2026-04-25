function a() {
    b();
}
function b() {
    c();
}
function c() {
    throw new Error("test error");
}

try {
    a();
} catch (e) {
    print("Caught error:", e.message);
    print("Stack trace:");
    print(e.stack);
}
