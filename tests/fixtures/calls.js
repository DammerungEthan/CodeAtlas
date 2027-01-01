const getData = () => [1, 2, 3];

function calculate(values) {
  return values.reduce((sum, value) => sum + value, 0);
}

function display(result) {
  console.log(result);
}

function run(callback) {
  const data = getData();
  const result = calculate(data);
  display(result);
  callback();
}

run(display);
