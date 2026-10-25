write("/shared/a", "hello")
x = read("/shared/a", 0, 5)
write("/shared/a", "world" if x == "hello" else "wrong")
sha256(read("/shared/a", 0, 5))
