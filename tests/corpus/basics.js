function load() { return [1]; }
function total(items) { return items.length; }
function show(value) { console.log(value); } //> -

const data = load(); //> load
show(total(data)); //> show, total

function outer() {
  function total() { return 0; }
  return total(); //> total@9
}

function shadowed(load) {
  return load(); //> -
}

let handler = load;
handler(); //> load
handler = total;
handler(data); //> total@2

const table = { run: load };
table["run"](); //> load
[1, 2].forEach(show);
