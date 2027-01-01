class Store {
  constructor() { this.items = []; }
  add(item) { this.check(item); this.items.push(item); } //> check, -
  check(item) { return item; }
  static make() { return new Store(); } //> -
}

class Logged extends Store {
  add(item) { super.add(item); } //> add@3
  check(item) { return this.add(item); } //> add@9
}

const store = new Store(); //> -
store.add(1); //> add@3
Store.make(); //> make

const api = {
  get() { return this.parse(); }, //> parse
  parse() { return 1; },
};
api.get(); //> get

function use(anything) {
  anything.add(2); //> -
}
use(store); //> use
