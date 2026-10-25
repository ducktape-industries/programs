def work():
    for i in range(100):
        write("/shared/bench/"+str(i), "item "+str(i))
    for i in range(100):
        write("/shared/bench/"+str(i), "updated "+str(i))
work()
"done"
