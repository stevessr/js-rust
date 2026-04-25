
function* gen() {
  yield* [1, 2, 3];
  yield* (function*() { yield 4; yield 5; })();
}

const g = gen();
console.log(g.next());
console.log(g.next());
console.log(g.next());
console.log(g.next());
console.log(g.next());
console.log(g.next());
