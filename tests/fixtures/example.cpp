// A small order book, to try CodeAtlas with C++.
#include <iostream>
#include <string>
#include <vector>

namespace shop {

int parse(const std::string& text);

struct Order {
    std::string item;
    int units;
};

class Basket {
public:
    explicit Basket(int limit = 10) : limit_(limit) {}

    bool add(const Order& order);
    int total() const;
    virtual void report() const { std::cout << total() << '\n'; }

private:
    std::vector<Order> orders_;
    int limit_;
};

bool Basket::add(const Order& order) {
    if (total() >= limit_) {
        return false;
    }
    orders_.push_back(order);
    return true;
}

int Basket::total() const {
    int sum = 0;
    for (const auto& order : orders_) {
        sum += order.units;
    }
    return sum;
}

Order make_order(const std::string& item, int units = 1) {
    return Order{item, units};
}

int parse(const std::string& text) {
    return std::stoi(text);
}

}  // namespace shop

template <typename T>
T twice(T value) {
    return value + value;
}

int main(int argc, char** argv) {
    shop::Basket basket(5);
    int units = shop::parse(argv[1]);
    auto doubled = twice(units);
    auto order = shop::make_order("apple", doubled);
    basket.add(order);
    auto show = [&basket](int times) { basket.report(); return times; };
    show(argc);
    return basket.total() > 0 ? 0 : 1;
}
