#include <cstdio>

#define SQUARE(x) ((x) * (x))

namespace math {
int twice(int value) { return value * 2; }
double twice(double value) { return value * 2; }
}

int helper() { return 1; }

int main() {
    int a = math::twice(1); //> twice@6
    double b = math::twice(1.5); //> twice@7
    int c = SQUARE(a); //> SQUARE
    helper(); //> helper
    std::printf("%d", c); //> -
    auto show = [](int v) { return v; };
    show(c); //> show
    int (*pointer)() = helper;
    pointer(); //> helper
    return static_cast<int>(b);
}
