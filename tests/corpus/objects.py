class Store:
    def __init__(self):
        self.items = []

    def add(self, item):
        self.check(item)  #> check@8|check@22

    def check(self, item):
        return item

    @staticmethod
    def make():
        return Store()  #> -

    @classmethod
    def build(cls):
        return cls.make()  #> make

class Logged(Store):
    def add(self, item):
        super().add(item)  #> add@5
    def check(self, item):
        return item

store = Store()  #> -
store.add(1)  #> add@5
Store.make()  #> make

def use(anything):
    anything.add(2)  #> -

use(store)  #> use
