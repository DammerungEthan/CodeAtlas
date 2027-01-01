import os

def load():
    return [1]

def total(items):
    return len(items)  #> -

def show(value):
    print(value)  #> -

data = load()  #> load
show(total(data))  #> show, total
os.getcwd()  #> -

def outer():
    def total():
        return 0
    return total()  #> total@17

def shadowed(load):
    return load()  #> -

handler = load
handler()  #> load

def rebind():
    global show
    show = print

def pick(flag):
    chosen = load if flag else total
    return chosen()  #> load|total@6
