// A small lending library, to try CodeAtlas with.
import { sendMail } from "./mail.js";

const FEE_PER_DAY = 0.5;
const LOAN_DAYS = 14;

const money = (amount) => `${amount.toFixed(2)} EUR`;

function addDays(date, days) {
  const copy = new Date(date);
  copy.setDate(copy.getDate() + days);
  return copy;
}

function daysBetween(from, to) {
  return Math.floor((to - from) / 86400000);
}

const store = {
  save(key, value) {
    localStorage.setItem(key, JSON.stringify(value));
  },
  load(key) {
    return JSON.parse(localStorage.getItem(key) ?? "[]");
  },
  append(key, item) {
    const list = this.load(key);
    list.push(item);
    this.save(key, list);
    return item;
  },
};

function createBook(title, copies) {
  return { title, copies };
}

function registerBook(title, copies) {
  const book = createBook(title, copies);
  return store.append("books", book);
}

function findBook(title) {
  return store.load("books").find((book) => book.title === title);
}

function createLoan(book, member) {
  const due = addDays(new Date(), LOAN_DAYS);
  return { book, member, due };
}

function lend(title, member) {
  const book = findBook(title);
  const loan = createLoan(book, member);
  store.append("loans", loan);
  notify(member, loan);
  return loan;
}

function writeReminder(member, loan) {
  return `Hi ${member.name}, ${loan.book.title} is due soon.`;
}

function notify(member, loan) {
  const text = writeReminder(member, loan);
  sendMail(member.email, text);
}

function lateFee(loan, returned) {
  const late = daysBetween(loan.due, returned);
  return late > 0 ? late * FEE_PER_DAY : 0;
}

function giveBack(loan) {
  const fee = lateFee(loan, new Date());
  console.log(money(fee));
  return fee;
}

function main() {
  registerBook("Hopscotch", 2);
  const member = { name: "Ada", email: "ada@example.com" };
  const loan = lend("Hopscotch", member);
  const fee = giveBack(loan);
  console.log(money(fee));
}

main();
