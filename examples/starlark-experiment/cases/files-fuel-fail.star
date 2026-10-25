write("/shared/rolled-back", "must disappear")
def heavy():
    n = 0
    for i in range(100000000):
        n += i
    return n
heavy()
