#include <memory>
#include <vector>

struct Shape {
    virtual int area() { return 0; }
    int twice() { return area() * 2; } //> area@5|area@10
};

struct Square : Shape {
    int area() override { return 4; }
};

struct Box {
    Square inner;
    Square& get() { return inner; }
};

int measure(Shape& shape) {
    return shape.area(); //> area@5|area@10
}

int main() {
    Square square;
    square.area(); //> area@10
    square.twice(); //> twice
    measure(square); //> measure
    auto owned = std::make_unique<Square>(); //> -
    owned->area(); //> area@10
    Box box;
    box.get().area(); //> area@10, get
    std::vector<Square> squares;
    squares[0].area(); //> area@10
    squares.size(); //> -
    return 0;
}
