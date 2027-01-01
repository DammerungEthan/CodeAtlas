const TAX = 0.21;

function loadOrders() {
  return fetchOrders("/api/orders");
}

const applyTax = (amount) => amount + amount * TAX;

function total(orders) {
  const sum = orders.reduce((acc, order) => acc + order.price, 0);
  return applyTax(sum);
}

class Report {
  render(value) {
    this.header();
    console.log(format(value));
  }

  header() {
    console.log("Report");
  }
}

function format(value) {
  return value > 0 ? `${value} EUR` : "empty";
}

function main() {
  const orders = loadOrders();
  const result = total(orders);
  const report = new Report();
  report.render(result);
  console.log(format(result));
}

main();
