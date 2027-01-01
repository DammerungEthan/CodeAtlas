function add(a, b) {
  return a + b;
}

const double = (x) => x * 2;
const square = x => x * x;

const subtract = function (a, b) {
  return a - b;
};

const alias = function inner(value) {};

class Calculator {
  total = 0;

  constructor(start = 0) {}

  static create({ start }, ...rest) {}

  get value() {
    return this.total;
  }

  reset = () => {};
}

const api = {
  load(url) {},
  save: async (data) => {},
};

[1, 2].map((n) => n);

function* ids() {}

function outer() {
  function nested() {}
}

module.exports.run = function () {};
