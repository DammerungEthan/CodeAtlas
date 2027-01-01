from collections import deque

def fetch():
    return 42

def calculate(value: int, scale=2, *args, **kwargs):
    return value * scale

def show(value):
    print(value)

class Worker:
    def run(self, value):
        return self.process(value)

    def process(self, value):
        return calculate(value)

    @classmethod
    def create(cls):
        return cls.build()

    @staticmethod
    def build():
        return fetch()

double = lambda x: calculate(x)

def main():
    data = fetch()
    result = calculate(data)
    show(result)
